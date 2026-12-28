//! The asking side: a connection opened with `hello`, then one request at a time. A serving side
//! of another protocol is still talked to (its `hello`, `projects`, `show`); an op that needs the
//! same protocol is refused here, before it is sent.

use crate::frame;
use crate::msg::{Event, Hello, Op, PROTO, Projects, Reply, Request, from_server};
use crate::transport::{Connector, Duplex};
use crate::{Error, mismatch};
use std::io::BufReader;
use std::time::Duration;

pub struct Client {
    conn: BufReader<Box<dyn Duplex>>,
    next: u64,
    me: Hello,
    /// The serving side's hello.
    pub peer: Hello,
}

impl Client {
    /// A connection, and the hellos exchanged.
    pub fn connect(connector: &dyn Connector, me: Hello) -> Result<Client, Error> {
        Self::connect_limited(connector, me, None)
    }

    /// A connection bounded in its connect, hello and every read and write.
    pub fn connect_within(
        connector: &dyn Connector,
        me: Hello,
        limit: Duration,
    ) -> Result<Client, Error> {
        Self::connect_limited(connector, me, Some(limit))
    }

    fn connect_limited(
        connector: &dyn Connector,
        me: Hello,
        limit: Option<Duration>,
    ) -> Result<Client, Error> {
        let mut conn = match limit {
            Some(limit) => connector.connect_within(limit)?,
            None => connector.connect()?,
        };
        if let Some(limit) = limit {
            conn.set_timeout(Some(limit))?;
        }
        let mut client = Client {
            conn: BufReader::new(conn),
            next: 1,
            me: me.clone(),
            peer: Hello::default(),
        };
        match client.send(Op::Hello(me))? {
            Reply::Hello(h) => client.peer = h,
            other => return Err(Error::Message(format!("hello answered with {other:?}"))),
        }
        Ok(client)
    }

    /// Both sides speak this protocol: every op may be asked.
    pub fn same_proto(&self) -> bool {
        self.peer.proto == PROTO
    }

    /// `op`'s reply; `Refused` with the serving side's reason, `OtherProto` without asking.
    pub fn call(&mut self, op: Op) -> Result<Reply, Error> {
        if op.needs_same_proto() && !self.same_proto() {
            return Err(Error::OtherProto(mismatch(&self.me, &self.peer)));
        }
        self.send(op)
    }

    fn send(&mut self, op: Op) -> Result<Reply, Error> {
        let id = self.next;
        self.next += 1;
        let name = op.name();
        frame::write(self.conn.get_mut(), &Request { id, op }.to_value())?;
        loop {
            match from_server(frame::read(&mut self.conn)?)? {
                // an event on a connection that did not subscribe: not this answer
                Err(_) => continue,
                Ok(raw) if raw.id == id => {
                    return raw.reply(name)?.result.map_err(Error::Refused);
                }
                Ok(raw) if raw.id == 0 => {
                    let why = raw.result.err().unwrap_or_default();
                    return Err(Error::Refused(why));
                }
                Ok(_) => continue,
            }
        }
    }

    pub fn projects(&mut self) -> Result<Projects, Error> {
        match self.call(Op::Projects)? {
            Reply::Projects(p) => Ok(p),
            other => Err(Error::Message(format!("projects answered with {other:?}"))),
        }
    }

    /// The connection made a stream of events (`subscribe`): it asks for nothing more.
    pub fn subscribe(mut self) -> Result<Events, Error> {
        self.call(Op::Subscribe)?;
        Ok(Events { conn: self.conn })
    }
}

/// A subscribed connection's events.
pub struct Events {
    conn: BufReader<Box<dyn Duplex>>,
}

impl Events {
    /// The next event; `Closed` when the serving side ended.
    pub fn wait(&mut self) -> Result<Event, Error> {
        loop {
            if let Err(event) = from_server(frame::read(&mut self.conn)?)? {
                return Ok(event);
            }
        }
    }
}
