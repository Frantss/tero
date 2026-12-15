use tero_core::{Program, TimeKind, TypeId, TypeKind};
use wasm_encoder::ValType;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Repr {
    Empty,
    Bool,
    Int,
    Float,
    Decimal,
    Tag,
    Pointer,
    View,
    Union,
    Address,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub size: u32,
    pub align: u32,
}

impl Repr {
    pub fn wasm(self) -> &'static [ValType] {
        match self {
            Repr::Empty => &[],
            Repr::Bool | Repr::Tag | Repr::Pointer => &[ValType::I32],
            Repr::Int | Repr::View | Repr::Union | Repr::Address => &[ValType::I64],
            Repr::Float => &[ValType::F64],
            Repr::Decimal => &[ValType::I64, ValType::I64],
        }
    }

    pub fn slot(self) -> Slot {
        let (size, align) = match self {
            Repr::Empty => (0, 1),
            Repr::Bool => (1, 1),
            Repr::Tag | Repr::Pointer => (4, 4),
            Repr::Int | Repr::Float | Repr::View | Repr::Union | Repr::Address => (8, 8),
            Repr::Decimal => (16, 8),
        };
        Slot { size, align }
    }

    pub fn holds_addresses(self) -> bool {
        matches!(self, Repr::Pointer | Repr::View | Repr::Union)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldLayout {
    pub ty: TypeId,
    pub repr: Repr,
    pub offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockLayout {
    pub size: u32,
    pub align: u32,
    pub fields: Vec<FieldLayout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Scalar,
    String,
    Record(BlockLayout),
    Sum {
        variants: Vec<BlockLayout>,
    },
    Union {
        members: Vec<TypeId>,
    },
    Array {
        item: TypeId,
        stride: u32,
    },
    Map {
        key: TypeId,
        value: TypeId,
        entry: BlockLayout,
    },
    Set {
        item: TypeId,
        stride: u32,
    },
    Function,
    Time(TimeKind),
    Address,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeLayout {
    pub repr: Repr,
    pub shape: Shape,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layouts {
    types: Vec<TypeLayout>,
}

impl Layouts {
    pub fn compute(program: &Program) -> Layouts {
        let reprs: Vec<Repr> = program.types.iter().map(|ty| repr_of(&ty.kind)).collect();
        let types = program
            .types
            .iter()
            .zip(&reprs)
            .map(|(ty, &repr)| TypeLayout {
                repr,
                shape: shape_of(&ty.kind, &reprs),
            })
            .collect();
        Layouts { types }
    }

    pub fn get(&self, ty: TypeId) -> &TypeLayout {
        &self.types[ty.0 as usize]
    }

    pub fn repr(&self, ty: TypeId) -> Repr {
        self.get(ty).repr
    }
}

fn repr_of(kind: &TypeKind) -> Repr {
    match kind {
        TypeKind::Unit | TypeKind::Never => Repr::Empty,
        TypeKind::Bool => Repr::Bool,
        TypeKind::Int => Repr::Int,
        TypeKind::Float => Repr::Float,
        TypeKind::Decimal => Repr::Decimal,
        TypeKind::String | TypeKind::Array(_) | TypeKind::Map(..) | TypeKind::Set(_) => Repr::View,
        TypeKind::Sum { variants } if variants.iter().all(|variant| variant.fields.is_empty()) => {
            Repr::Tag
        }
        TypeKind::Union { .. } => Repr::Union,
        TypeKind::Address(_) => Repr::Address,
        TypeKind::Record { .. }
        | TypeKind::Sum { .. }
        | TypeKind::Function { .. }
        | TypeKind::Time(_) => Repr::Pointer,
    }
}

fn shape_of(kind: &TypeKind, reprs: &[Repr]) -> Shape {
    let repr = |ty: &TypeId| reprs[ty.0 as usize];
    match kind {
        TypeKind::Unit
        | TypeKind::Never
        | TypeKind::Bool
        | TypeKind::Int
        | TypeKind::Float
        | TypeKind::Decimal => Shape::Scalar,
        TypeKind::String => Shape::String,
        TypeKind::Record { fields } => Shape::Record(block(
            0,
            1,
            fields.iter().map(|field| (field.ty, repr(&field.ty))),
        )),
        TypeKind::Sum { variants } => Shape::Sum {
            variants: variants
                .iter()
                .map(|variant| {
                    block(
                        tero_abi::SUM_TAG_SIZE,
                        tero_abi::SUM_TAG_SIZE,
                        variant
                            .fields
                            .iter()
                            .map(|field| (field.ty, repr(&field.ty))),
                    )
                })
                .collect(),
        },
        TypeKind::Union { members } => Shape::Union {
            members: members.clone(),
        },
        TypeKind::Array(item) => Shape::Array {
            item: *item,
            stride: stride(repr(item).slot()),
        },
        TypeKind::Map(key, value) => Shape::Map {
            key: *key,
            value: *value,
            entry: ordered_block(0, 1, [(*key, repr(key)), (*value, repr(value))]),
        },
        TypeKind::Set(item) => Shape::Set {
            item: *item,
            stride: stride(repr(item).slot()),
        },
        TypeKind::Function { .. } => Shape::Function,
        TypeKind::Time(kind) => Shape::Time(*kind),
        TypeKind::Address(_) => Shape::Address,
    }
}

fn stride(slot: Slot) -> u32 {
    round_up(slot.size, slot.align)
}

fn round_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align) * align
}

fn ordered_block(
    start: u32,
    min_align: u32,
    fields: impl IntoIterator<Item = (TypeId, Repr)>,
) -> BlockLayout {
    let mut offset = start;
    let mut align = min_align;
    let fields = fields
        .into_iter()
        .map(|(ty, repr)| {
            let slot = repr.slot();
            offset = round_up(offset, slot.align);
            let field = FieldLayout { ty, repr, offset };
            offset += slot.size;
            align = align.max(slot.align);
            field
        })
        .collect();
    BlockLayout {
        size: round_up(offset, align),
        align,
        fields,
    }
}

fn block(
    start: u32,
    min_align: u32,
    fields: impl IntoIterator<Item = (TypeId, Repr)>,
) -> BlockLayout {
    let fields: Vec<(TypeId, Repr)> = fields.into_iter().collect();
    let mut order: Vec<usize> = (0..fields.len()).collect();
    order.sort_by_key(|&index| std::cmp::Reverse(fields[index].1.slot().align));
    let placed = ordered_block(start, min_align, order.iter().map(|&index| fields[index]));
    let mut declared = placed.fields.clone();
    for (position, &index) in order.iter().enumerate() {
        declared[index] = placed.fields[position].clone();
    }
    BlockLayout {
        fields: declared,
        ..placed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tero_core::{FieldDef, TypeDef, VariantDef};

    fn program(types: Vec<TypeDef>) -> Program {
        Program {
            types,
            brands: Vec::new(),
            capabilities: Vec::new(),
            functions: Vec::new(),
            handlers: Vec::new(),
            machines: Vec::new(),
            constants: Vec::new(),
            entry: tero_core::FunctionId(0),
            tests: Vec::new(),
            suites: Vec::new(),
            undecided: Vec::new(),
        }
    }

    fn named(name: &str, kind: TypeKind) -> TypeDef {
        TypeDef {
            name: name.to_string(),
            kind,
        }
    }

    fn field(name: &str, ty: u32) -> FieldDef {
        FieldDef {
            name: name.to_string(),
            ty: TypeId(ty),
        }
    }

    #[test]
    fn record_fields_are_packed_by_alignment_and_kept_in_declaration_order() {
        let layouts = Layouts::compute(&program(vec![
            named("Bool", TypeKind::Bool),
            named("Int", TypeKind::Int),
            named("String", TypeKind::String),
            named(
                "Line",
                TypeKind::Record {
                    fields: vec![field("paid", 0), field("amount", 1), field("label", 2)],
                },
            ),
        ]));
        let Shape::Record(line) = &layouts.get(TypeId(3)).shape else {
            panic!("a record");
        };
        let offsets: Vec<u32> = line.fields.iter().map(|field| field.offset).collect();
        assert_eq!(offsets, vec![16, 0, 8]);
        assert_eq!((line.size, line.align), (24, 8));
        assert_eq!(layouts.repr(TypeId(3)), Repr::Pointer);
    }

    #[test]
    fn sums_without_fields_are_tags_and_others_start_after_the_tag() {
        let layouts = Layouts::compute(&program(vec![
            named("Int", TypeKind::Int),
            named(
                "ExitCode",
                TypeKind::Sum {
                    variants: vec![
                        VariantDef {
                            name: "Success".to_string(),
                            fields: Vec::new(),
                        },
                        VariantDef {
                            name: "Failure".to_string(),
                            fields: vec![field("code", 0)],
                        },
                    ],
                },
            ),
            named(
                "Stage",
                TypeKind::Sum {
                    variants: vec![VariantDef {
                        name: "Gentle".to_string(),
                        fields: Vec::new(),
                    }],
                },
            ),
        ]));
        assert_eq!(layouts.repr(TypeId(1)), Repr::Pointer);
        assert_eq!(layouts.repr(TypeId(2)), Repr::Tag);
        let Shape::Sum { variants } = &layouts.get(TypeId(1)).shape else {
            panic!("a sum");
        };
        assert_eq!(variants[0].size, 4);
        assert_eq!(variants[1].fields[0].offset, 8);
        assert_eq!(variants[1].size, 16);
    }

    #[test]
    fn strings_and_arrays_are_views() {
        let layouts = Layouts::compute(&program(vec![
            named("Bool", TypeKind::Bool),
            named("Flags", TypeKind::Array(TypeId(0))),
            named("String", TypeKind::String),
        ]));
        assert_eq!(layouts.repr(TypeId(1)), Repr::View);
        assert_eq!(layouts.repr(TypeId(2)), Repr::View);
        assert_eq!(
            layouts.get(TypeId(1)).shape,
            Shape::Array {
                item: TypeId(0),
                stride: 1
            }
        );
    }
}
