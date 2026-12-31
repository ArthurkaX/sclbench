//! The messages, one JSON object per line. A request is `{"id":N,"op":…,…}`, its answer
//! `{"id":N,"ok":true,…}` or `{"id":N,"ok":false,"error":…}`; an event (`{"event":…,…}`) has no
//! id and comes only on a connection that asked for it (`subscribe`). The fields of an answer are
//! the op's own (`Reply`): the asking side knows which op it sent under the id, so the line names
//! none.
//!
//! What a side of another protocol still reads: `hello`, `projects` and `show` (the status and the
//! window); every field it does not know is skipped and every one it lacks takes its default, so a
//! newer field never breaks an older side's status.

use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The version of these messages. A side whose `hello` says another one is shown and asked for
/// its status only: no write, no cancel (`Op::needs_same_proto`).
pub const PROTO: u32 = 3;

/// Who speaks: the first request on a connection and its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Hello {
    /// `s7daemon` or `sclbench-gui`.
    pub app: String,
    /// The program's version (`0.1.0`).
    pub version: String,
    pub proto: u32,
    /// Seconds since the program started (its status: `running 2 h`).
    pub since_s: u64,
    /// Its process: the asking side lets it take the foreground (`AllowSetForegroundWindow`)
    /// before `show` or `open`, which Windows refuses a program the user did not touch last.
    pub pid: u32,
}

impl Hello {
    /// This side's hello: the protocol of this build.
    pub fn new(app: &str, version: &str, since_s: u64) -> Hello {
        Hello {
            app: app.into(),
            version: version.into(),
            proto: PROTO,
            since_s,
            pid: std::process::id(),
        }
    }
}

/// An S7 program in the Manager's tree: its name and its parent's (the station or CPU).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Program {
    pub name: String,
    pub parent: String,
}

/// A project open in SIMATIC Manager, as the tray sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Project {
    pub name: String,
    /// The project folder; none when the Manager's title gave none.
    pub path: Option<String>,
    /// The Manager shows its online view.
    pub online: bool,
    /// In the Manager's active window.
    pub active: bool,
    /// The S7 program the selection is in (the active project only).
    pub program: Option<Program>,
    /// The blocks selected in the Manager's list (the active project only).
    pub selected: Vec<String>,
    /// Its sync folder (`<project>-s7sync`), when the path gives one.
    pub sync: Option<String>,
    /// The `.sclb` the sync folder is linked to (`sclb =` in its `s7sync.ini`).
    pub sclb: Option<String>,
    /// The build of that `.sclb` written into it last (`build =`): the BASE of the next
    /// `sclbench build --patch`.
    pub build: Option<String>,
    /// Items changed on disk since the last sync; none when not known (never synced, being read).
    pub changed: Option<usize>,
    /// Nothing runs, and neither the Manager nor an editor shows a dialog.
    pub quiet: bool,
}

/// A run of the tray going on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Running {
    /// `STEP 7 -> Disk of plant`.
    pub what: String,
    /// Its line in the quick window's header when the state was sent: `running: … · generate
    /// 120/446 · 18 s`. A state goes out at a run's start and end, not at each stage.
    pub line: String,
    pub seconds: u64,
    /// The run's id, when it has one (`write-…`, `keep-…`): a window following an accepted run
    /// tells the same run going on from another run or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// The answer to `projects`, and the `state` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Projects {
    /// A SIMATIC Manager runs (with a project or without).
    pub manager: bool,
    pub projects: Vec<Project>,
    pub running: Option<Running>,
}

impl Projects {
    /// The project of the Manager's active window, else the first.
    pub fn active(&self) -> Option<&Project> {
        self.projects
            .iter()
            .find(|p| p.active)
            .or(self.projects.first())
    }
}

/// Where `write_build` writes: a project already there, or a new copy of the original.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
    /// A new copy laid out from the `.sclb` into `copy_to`, added to the Manager's list as `name`.
    Copy { copy_to: String, name: String },
    /// The project in this folder (a copy written before, or the user's own copy).
    Path { path: String },
}

/// `write_build`: a build of a `.sclb` written into STEP 7 by the tray (`s7daemon::ops::write_build`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteBuild {
    pub sclb: String,
    /// The build folder (`sclbench build`'s OUT).
    pub build: String,
    /// The program folder under it (`PLC`).
    pub plc: String,
    pub target: Target,
    /// `order.txt` (a first write) or `patch.txt` (the changes since a write).
    pub order: String,
    /// `sclbench verify` after the write.
    pub verify: bool,
    /// The original project (the one open in SIMATIC Manager): a block that fails to compile
    /// gets its original back from it. A side that sends none: the folder the `.sclb` was
    /// imported from, when it is on this PC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
}

/// `keep_original`: put the stored original of one block into the written copy and cut its
/// source unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepOriginal {
    pub sclb: String,
    pub block: String,
    /// Why the original is kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The sync/STEP 7 program to use when the copy has several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plc: Option<String>,
    /// Check and print what would happen; write nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
    /// The fingerprint the dry run returned; a confirmed request sends it back, so a copy or
    /// source that changed since the check is refused before any backup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

/// Which menu `menu` describes, or `front` for the one the foreground calls for now:
/// SIMATIC Manager's project commands while it is in front, the tray icon's otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MenuFor {
    #[default]
    Manager,
    Tray,
    Front,
    Tia,
}

/// The kind of a menu line: a greyed note, a separator, a command or a submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MenuKind {
    Note,
    Separator,
    #[default]
    Entry,
    Submenu,
}

impl MenuKind {
    pub fn is_entry(&self) -> bool {
        *self == MenuKind::Entry
    }
}

/// One line of a menu as a show builds it: a command has its id, its accelerator key, the text
/// shown, whether it is enabled and why not, and the project it acts on. Notes, separators and
/// submenus carry their text and, for a submenu, their own lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MenuLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub submenu: Vec<MenuLine>,
    #[serde(default, skip_serializing_if = "MenuKind::is_entry")]
    pub kind: MenuKind,
}

/// `menu`: the rows a show would build, read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Menu {
    #[serde(rename = "for")]
    pub which: MenuFor,
}

impl Menu {
    pub fn lines(lines: Vec<MenuLine>) -> Reply {
        Reply::Menu(MenuReply { lines })
    }
}

/// The answer to `menu`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MenuReply {
    pub lines: Vec<MenuLine>,
}

/// `choose`: the command a click would choose, by its id or its key (`1`, `O`, `Q`…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Choose {
    /// The command's id (`Command::id`); on the wire `command`, since `id` is the request's.
    #[serde(rename = "command", default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
}

/// The answer to `choose`: the run started (when it starts one), the command and project, and
/// for a dry run what would be checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Chosen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
}

/// `show`: the quick window over the Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Show {
    /// The page of this project (its folder); none: the active project's.
    pub project: Option<String>,
}

/// `open`: what the GUI opens; the tray sends it to the GUI's channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Open {
    /// A `.sclb` or a STEP 7 project folder; none: only the window to the front.
    pub path: Option<String>,
    /// The block to show (`FB110`).
    pub block: Option<String>,
}

/// `cancel`: the run stops after the object it writes now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Cancel {
    /// The run, as `accepted` named it; none: the one going on.
    pub run: Option<String>,
}

/// A request: what the asking side wants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Hello(Hello),
    Projects,
    WriteBuild(WriteBuild),
    KeepOriginal(KeepOriginal),
    Cancel(Cancel),
    Show(Show),
    Subscribe,
    Open(Open),
    Menu(Menu),
    Choose(Choose),
}

/// The ops this protocol knows, as they are spelled on the wire.
pub const OPS: [&str; 10] = [
    "hello",
    "projects",
    "write_build",
    "keep_original",
    "cancel",
    "show",
    "subscribe",
    "open",
    "menu",
    "choose",
];

impl Op {
    /// Its name on the wire.
    pub fn name(&self) -> &'static str {
        match self {
            Op::Hello(_) => "hello",
            Op::Projects => "projects",
            Op::WriteBuild(_) => "write_build",
            Op::KeepOriginal(_) => "keep_original",
            Op::Cancel(_) => "cancel",
            Op::Show(_) => "show",
            Op::Subscribe => "subscribe",
            Op::Open(_) => "open",
            Op::Menu(_) => "menu",
            Op::Choose(_) => "choose",
        }
    }

    /// Whether it changes something only a side of the same protocol may be asked for: a side of
    /// another one gets the status and the window only (SPEC 3.5).
    pub fn needs_same_proto(&self) -> bool {
        matches!(
            self,
            Op::WriteBuild(_) | Op::KeepOriginal(_) | Op::Cancel(_) | Op::Choose(_)
        )
    }
}

/// `{"id":N,"op":…}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub op: Op,
}

/// The answer's fields, by the op asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Hello(Hello),
    Projects(Projects),
    /// `write_build` taken: its run's name, which the events carry.
    Accepted(Accepted),
    /// `menu`: the lines a show would build.
    Menu(MenuReply),
    /// `choose`: what the chosen command does, or would do for a dry run.
    Chosen(Chosen),
    /// Done, nothing to say: `show`, `subscribe`, `open`, `cancel`.
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Accepted {
    pub run: String,
}

/// `{"id":N,"ok":…}`: the reply, or why the op was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub id: u64,
    pub result: Result<Reply, String>,
}

/// How far a run is (`progress.rs`'s phase and count).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Progress {
    pub run: String,
    /// `symbols`, `compile`, `put-back`, `verify`…
    pub phase: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
    /// The object being written (`FB12`).
    pub item: Option<String>,
}

/// A step of a write ended: `copy`, `symbols`, `sources`, `verify`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Step {
    pub run: String,
    pub name: String,
    pub outcome: String,
}

/// A run ended: the report as `s7daemon-cli` prints it, with `import_json` and `verify`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Finished {
    pub run: String,
    pub report: Value,
}

/// What the tray says without being asked, on a subscribed connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The open projects changed, or a run started or ended.
    State(Projects),
    Progress(Progress),
    Step(Step),
    Done(Finished),
}

fn object(value: Value) -> Result<Map<String, Value>, Error> {
    match value {
        Value::Object(map) => Ok(map),
        other => Err(Error::Message(format!("not an object: {other}"))),
    }
}

fn to_object<T: Serialize>(value: &T) -> Map<String, Value> {
    match serde_json::to_value(value) {
        Ok(Value::Object(map)) => map,
        // every message type is a struct or a tagged enum: an object always (a test serializes
        // each)
        _ => Map::new(),
    }
}

fn shape(e: serde_json::Error) -> Error {
    Error::Message(e.to_string())
}

impl Request {
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".into(), self.id.into());
        map.extend(to_object(&self.op));
        Value::Object(map)
    }

    /// The request in `value`. An op this protocol does not know is `UnknownOp` with the id, so
    /// that the answer can name it.
    pub fn from_value(value: Value) -> Result<Request, Error> {
        let mut map = object(value)?;
        let id = map
            .remove("id")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| Error::Message("a request without a numeric id".into()))?;
        let op = map
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Message(format!("request {id} without an op")))?;
        if !OPS.contains(&op) {
            return Err(Error::UnknownOp {
                id,
                op: op.to_string(),
            });
        }
        let op = serde_json::from_value(Value::Object(map)).map_err(shape)?;
        Ok(Request { id, op })
    }
}

impl Reply {
    fn fields(&self) -> Map<String, Value> {
        match self {
            Reply::Hello(h) => to_object(h),
            Reply::Projects(p) => to_object(p),
            Reply::Accepted(a) => to_object(a),
            Reply::Menu(m) => to_object(m),
            Reply::Chosen(c) => to_object(c),
            Reply::Done => Map::new(),
        }
    }

    /// The reply to `op` in an answer's fields.
    pub fn for_op(op: &str, fields: Map<String, Value>) -> Result<Reply, Error> {
        let value = Value::Object(fields);
        Ok(match op {
            "hello" => Reply::Hello(serde_json::from_value(value).map_err(shape)?),
            "projects" => Reply::Projects(serde_json::from_value(value).map_err(shape)?),
            "write_build" | "keep_original" => {
                Reply::Accepted(serde_json::from_value(value).map_err(shape)?)
            }
            "choose" => Reply::Chosen(serde_json::from_value(value).map_err(shape)?),
            "menu" => Reply::Menu(serde_json::from_value(value).map_err(shape)?),
            _ => Reply::Done,
        })
    }
}

impl Response {
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".into(), self.id.into());
        match &self.result {
            Ok(reply) => {
                map.insert("ok".into(), true.into());
                map.extend(reply.fields());
            }
            Err(why) => {
                map.insert("ok".into(), false.into());
                map.insert("error".into(), why.clone().into());
            }
        }
        Value::Object(map)
    }
}

impl Event {
    pub fn to_value(&self) -> Value {
        Value::Object(to_object(self))
    }
}

/// An answer before it is read as the reply to its op: the id, and the fields or the error.
#[derive(Debug, Clone, PartialEq)]
pub struct RawResponse {
    pub id: u64,
    pub result: Result<Map<String, Value>, String>,
}

impl RawResponse {
    /// Read as the answer to `op`.
    pub fn reply(self, op: &str) -> Result<Response, Error> {
        let result = match self.result {
            Ok(fields) => Ok(Reply::for_op(op, fields)?),
            Err(why) => Err(why),
        };
        Ok(Response {
            id: self.id,
            result,
        })
    }
}

/// A line of the serving side: an event (it has `event`), else an answer (`id`, `ok`).
pub fn from_server(value: Value) -> Result<Result<RawResponse, Event>, Error> {
    let mut map = object(value)?;
    if map.contains_key("event") {
        let event = serde_json::from_value(Value::Object(map)).map_err(shape)?;
        return Ok(Err(event));
    }
    let id = map
        .remove("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| Error::Message("an answer without a numeric id".into()))?;
    let ok = map
        .remove("ok")
        .and_then(|v| v.as_bool())
        .ok_or_else(|| Error::Message(format!("answer {id} without ok")))?;
    let result = if ok {
        Ok(map)
    } else {
        Err(map
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("refused without a reason")
            .to_string())
    };
    Ok(Ok(RawResponse { id, result }))
}
