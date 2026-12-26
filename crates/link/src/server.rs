//! The serving side: one thread per connection, each request answered in turn by a `Handler`.
//! `hello` and `subscribe` are answered here: the first records who asks (its protocol decides
//! whether it may ask for a write), the second turns the connection into a stream of events
//! (`Hub::publish`) and reads no more requests from it.

use crate::frame;
use crate::msg::{Event, Hello, Op, PROTO, Reply, Request, Response};
use crate::transport::{Duplex, Listener};
use crate::{Error, mismatch};
use std::io::BufReader;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

/// What the serving program answers.
pub trait Handler: Send + Sync {
    /// Who serves.
    fn hello(&self) -> Hello;
    /// An op other than `hello` and `subscribe`: its reply, or why it is refused.
    fn call(&self, op: &Op) -> Result<Reply, String>;
    /// What a new subscriber is told first: the state as it is now.
    fn state(&self) -> Option<Event> {
        None
    }
}

/// The subscribed connections; an event goes to each.
#[derive(Default)]
pub struct Hub {
    subscribers: Mutex<Vec<Sender<Event>>>,
}

impl Hub {
    pub fn publish(&self, event: &Event) {
        self.lock().retain(|s| s.send(event.clone()).is_ok());
    }

    /// How many connections listen (the tray watches the Manager for them only).
    pub fn subscribers(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Sender<Event>>> {
        self.subscribers.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Connections served until `accept` fails ten times running (one failure is a client that left
/// before it was taken).
pub fn serve(listener: &dyn Listener, handler: Arc<dyn Handler>, hub: Arc<Hub>) -> Error {
    let mut failures = 0;
    loop {
        match listener.accept() {
            Ok(conn) => {
                failures = 0;
                let (handler, hub) = (handler.clone(), hub.clone());
                std::thread::spawn(move || {
                    let _ = serve_conn(conn, handler.as_ref(), &hub);
                });
            }
            Err(e) => {
                failures += 1;
                if failures >= 10 {
                    return e;
                }
            }
        }
    }
}

fn answer(
    conn: &mut BufReader<Box<dyn Duplex>>,
    id: u64,
    result: Result<Reply, String>,
) -> Result<(), Error> {
    frame::write(conn.get_mut(), &Response { id, result }.to_value())
}

/// One connection, until the other side closes it. A line that is no request gets an answer
/// with id 0 and the connection goes on; a line too long, or cut off, ends it.
pub fn serve_conn(conn: Box<dyn Duplex>, handler: &dyn Handler, hub: &Hub) -> Result<(), Error> {
    let mut conn = BufReader::new(conn);
    let mut peer: Option<Hello> = None;
    loop {
        let value = match frame::read(&mut conn) {
            Ok(v) => v,
            Err(Error::Closed) => return Ok(()),
            Err(Error::Message(why)) => {
                answer(&mut conn, 0, Err(why))?;
                continue;
            }
            Err(e) => {
                let _ = answer(&mut conn, 0, Err(e.to_string()));
                return Err(e);
            }
        };
        let request = match Request::from_value(value) {
            Ok(r) => r,
            Err(Error::UnknownOp { id, op }) => {
                let me = handler.hello();
                let why = format!(
                    "unknown op {op:?}: {} {} speaks protocol {PROTO}",
                    me.app, me.version
                );
                answer(&mut conn, id, Err(why))?;
                continue;
            }
            Err(e) => {
                answer(&mut conn, 0, Err(e.to_string()))?;
                continue;
            }
        };
        let result = match &request.op {
            Op::Hello(h) => {
                peer = Some(h.clone());
                Ok(Reply::Hello(handler.hello()))
            }
            Op::Subscribe => {
                answer(&mut conn, request.id, Ok(Reply::Done))?;
                return stream(conn.into_inner(), handler, hub);
            }
            op if op.needs_same_proto() => match &peer {
                Some(p) if p.proto == PROTO => handler.call(op),
                Some(p) => Err(mismatch(&handler.hello(), p)),
                None => Err(format!("{}: say hello first", op.name())),
            },
            op => handler.call(op),
        };
        answer(&mut conn, request.id, result)?;
    }
}

/// The subscribed connection: the state first, then every event published, until a write fails
/// (the other side closed it).
fn stream(mut conn: Box<dyn Duplex>, handler: &dyn Handler, hub: &Hub) -> Result<(), Error> {
    let (tx, rx) = channel();
    hub.subscribers
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(tx);
    let mut last_state = handler.state();
    if let Some(first) = &last_state {
        frame::write(&mut conn, &first.to_value())?;
    }
    for event in rx {
        if matches!(event, Event::State(_)) {
            if last_state.as_ref() == Some(&event) {
                continue;
            }
            last_state = Some(event.clone());
        }
        frame::write(&mut conn, &event.to_value())?;
    }
    Ok(())
}
