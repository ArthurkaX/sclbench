//! The panel comparison's view types: sections, rows, fields and verdicts.

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum SectionId {
    Screens,
    Events,
    Tags,
    Alarms,
    TextLists,
    Limits,
    Connections,
    Languages,
    Recipes,
}

impl SectionId {
    pub const ALL: [SectionId; 9] = [
        SectionId::Screens,
        SectionId::Events,
        SectionId::Tags,
        SectionId::Alarms,
        SectionId::TextLists,
        SectionId::Limits,
        SectionId::Connections,
        SectionId::Languages,
        SectionId::Recipes,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Screens => "Screens",
            Self::Events => "Keys and buttons",
            Self::Tags => "Tags",
            Self::Alarms => "Alarms",
            Self::TextLists => "Text lists",
            Self::Limits => "Limits",
            Self::Connections => "Connections",
            Self::Languages => "Languages",
            Self::Recipes => "Recipes",
        }
    }

    pub(super) fn unit(self) -> (&'static str, &'static str) {
        match self {
            Self::Screens => ("screen", "screens"),
            Self::Events => ("key and button action", "key and button actions"),
            Self::Tags => ("tag", "tags"),
            Self::Alarms => ("alarm", "alarms"),
            Self::TextLists => ("text list", "text lists"),
            Self::Limits => ("limit", "limits"),
            Self::Connections => ("connection", "connections"),
            Self::Languages => ("language", "languages"),
            Self::Recipes => ("recipe", "recipes"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pill {
    Changed,
    OnlyA,
    OnlyB,
    Internal,
    ProjectOnly,
    NotUnderstood,
}

impl Pill {
    pub fn label(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::OnlyA => "only in A",
            Self::OnlyB => "only in B",
            Self::Internal => "internal",
            Self::ProjectOnly => "project only",
            Self::NotUnderstood => "not understood",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DetailField {
    pub name: String,
    pub a: Option<String>,
    pub b: Option<String>,
    pub differs: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    pub title: String,
    pub subtitle: String,
    pub pill: Pill,
    pub fields: Vec<DetailField>,
    /// Whether this row is counted in the report's difference count.
    pub counts: bool,
    pub note: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SectionView {
    pub id: SectionId,
    pub not_read: bool,
    pub count: usize,
    pub rows: Vec<Row>,
    pub note: Option<String>,
    /// Number of not-compared items in `note`, shown as one line above rows.
    pub note_count: usize,
    /// `N not understood (A x, B y)` when records in this section would not be read.
    pub skipped: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VerdictKind {
    Difference,
    Partial,
    Equal,
    Unrelated,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Verdict {
    pub kind: VerdictKind,
    pub main: String,
    /// Lines always shown in the verdict card; never counted.
    pub sub: String,
    /// The whole `not compared` list, shown on demand and never counted.
    pub not_compared: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ComparisonView {
    pub sections: Vec<SectionView>,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotSide {
    A,
    B,
}

impl SlotSide {
    pub fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }
}
