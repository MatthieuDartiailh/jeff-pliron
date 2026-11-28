use pliron::{
    context::Context,
    dialect::{Dialect, DialectName},
    op::Op,
    r#type::Type,
};

use crate::{
    ops::{
        FuncCallOp, FuncDeclOp, FuncDefOp, QubitAllocOp, QubitFreeOp, QubitGateOp, QubitMeasureOp,
        QuregAllocOp, QuregLengthOp, ScfForOp, ScfSwitchOp, ScfWhileOp,
    },
    types::{FloatArrayType, FloatType, IntArrayType, IntType, QubitType, QuregType},
};

pub const JEFF_DIALECT_NAME: &str = "jeff";

pub fn register_jeff_dialect(ctx: &mut Context) -> &mut Dialect {
    let dialect_name = DialectName::try_new(JEFF_DIALECT_NAME).expect("valid JEFF dialect name");
    Dialect::register(ctx, &dialect_name);

    QubitType::register(ctx);
    QuregType::register(ctx);
    IntType::register(ctx);
    IntArrayType::register(ctx);
    FloatType::register(ctx);
    FloatArrayType::register(ctx);

    QubitAllocOp::register(ctx);
    QubitFreeOp::register(ctx);
    QubitMeasureOp::register(ctx);
    QubitGateOp::register(ctx);
    QuregAllocOp::register(ctx);
    QuregLengthOp::register(ctx);
    ScfSwitchOp::register(ctx);
    ScfForOp::register(ctx);
    ScfWhileOp::register(ctx);
    FuncCallOp::register(ctx);
    FuncDeclOp::register(ctx);
    FuncDefOp::register(ctx);

    Dialect::register(ctx, &dialect_name)
}

pub fn jeff_dialect_name() -> DialectName {
    DialectName::try_new(JEFF_DIALECT_NAME).expect("valid JEFF dialect name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::QubitType;
    use pliron::{
        combine::{Parser, eof},
        parsable::{Parsable, parse_from_str},
        r#type::TypeHandle,
    };

    #[test]
    fn dialect_name_is_jeff() {
        assert_eq!(JEFF_DIALECT_NAME, "jeff");
        assert_eq!(jeff_dialect_name().to_string(), "jeff");
    }

    #[test]
    fn dialect_registration_registers_types_and_ops() {
        let mut ctx = Context::new();
        let dialect = register_jeff_dialect(&mut ctx);
        assert_eq!(dialect.name.to_string(), "jeff");

        let parsed = parse_from_str(TypeHandle::parser(()).and(eof()), &mut ctx, "jeff.qubit")
            .expect("JEFF qubit type should be registered");
        assert_eq!(parsed.0, QubitType::get(&ctx).into());
    }
}
