use tero_base::{Decimal, Value};
use tero_resolve::LocalId;

use crate::TyId;

#[derive(Clone, Debug, PartialEq)]
pub struct DecisionPlan {
    pub scrutinees: Vec<TyId>,
    pub arms: u32,
    pub templates: Vec<Vec<TemplatePiece>>,
    pub tree: Decision,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    Unreachable,
    Arm {
        arm: u32,
        bindings: Vec<Binding>,
        guarded: bool,
        otherwise: Option<Box<Decision>>,
    },
    Switch {
        place: Place,
        cases: Vec<(Constructor, Decision)>,
        default: Option<Box<Decision>>,
    },
    Test {
        place: Place,
        test: Test,
        then: Box<Decision>,
        otherwise: Box<Decision>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub local: LocalId,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub scrutinee: u32,
    pub path: Vec<Projection>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Projection {
    Field(u32),
    VariantField { variant: u32, field: u32 },
    UnionMember(u32),
    BrandValue,
    ArrayItem(u32),
    ArrayItemFromEnd(u32),
    ArrayRest { skip_front: u32, skip_back: u32 },
    TemplateCapture { template: u32, capture: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constructor {
    Bool(bool),
    Variant(u32),
    UnionMember(u32),
    ArrayLength { length: u32, or_more: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Equal(Value),
    IntRange { low: i64, high: i64 },
    DecimalRange { low: Decimal, high: Decimal },
    Template(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TemplatePiece {
    Text(String),
    Capture,
}
