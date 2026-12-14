mod generate;
#[rustfmt::skip]
mod generated;

use std::fmt;

pub use generate::render_table;
pub use generated::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleId(u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Approved,
    Provisional,
    Draft,
    Open,
    OnHold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    CompileError,
    Defect,
    Uncatalogued,
}

#[derive(Debug)]
pub struct RuleInfo {
    pub id: &'static str,
    pub status: Status,
    pub kind: Kind,
    pub section: &'static str,
}

impl RuleId {
    pub const fn from_index(index: u16) -> RuleId {
        RuleId(index)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn info(self) -> &'static RuleInfo {
        &RULES[self.index()]
    }

    pub fn as_str(self) -> &'static str {
        self.info().id
    }

    pub fn status(self) -> Status {
        self.info().status
    }

    pub fn kind(self) -> Kind {
        self.info().kind
    }

    pub fn binds(self) -> bool {
        matches!(
            self.status(),
            Status::Approved | Status::Provisional | Status::Draft
        )
    }

    pub fn find(id: &str) -> Option<RuleId> {
        RULES
            .iter()
            .position(|rule| rule.id == id)
            .map(|index| RuleId(index as u16))
    }

    pub fn all() -> impl Iterator<Item = RuleId> {
        (0..RULES.len()).map(|index| RuleId(index as u16))
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "[{}]", self.as_str())
    }
}

impl Status {
    pub fn parse(text: &str) -> Option<Status> {
        match text {
            "Approved" => Some(Status::Approved),
            "Provisional" => Some(Status::Provisional),
            "Draft" => Some(Status::Draft),
            "Open" => Some(Status::Open),
            "On hold" => Some(Status::OnHold),
            _ => None,
        }
    }
}
