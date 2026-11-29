use pliron::{
    attribute::Attribute,
    builtin::op_interfaces::{
        IsTerminatorInterface, IsolatedFromAboveInterface, NOpdsInterface, NResultsInterface,
        OneRegionInterface, SingleBlockRegionInterface, SymbolOpInterface,
    },
    builtin::{
        attributes::{
            BoolAttr, FPDoubleAttr, FPSingleAttr, IntegerAttr, StringAttr, TypeAttr, VecAttr,
        },
        type_interfaces::FunctionTypeInterface,
        types::FunctionType,
    },
    common_traits::Verify,
    context::{Context, Ptr},
    derive::pliron_op,
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};

use crate::{
    mapping::{JeffPayloadMapping, jeff_operation_mapping},
    ops::JeffOpKind,
    types::{FloatArrayType, FloatType, IntArrayType, IntType, QubitType, QuregType},
};

pub const ATTR_METADATA: &str = "jeff_metadata";
pub const ATTR_GATE_CONTROL_QUBITS: &str = "jeff_gate_control_qubits";
pub const ATTR_GATE_ADJOINT: &str = "jeff_gate_adjoint";
pub const ATTR_GATE_POWER: &str = "jeff_gate_power";
pub const ATTR_CUSTOM_NAME: &str = "jeff_gate_custom_name";
pub const ATTR_CUSTOM_NAME_INDEX: &str = "jeff_gate_custom_name_index";
pub const ATTR_CUSTOM_QUBITS: &str = "jeff_gate_num_qubits";
pub const ATTR_CUSTOM_PARAMS: &str = "jeff_gate_num_params";
pub const ATTR_PPR_PAULIS: &str = "jeff_gate_paulis";
pub const ATTR_CONSTANT: &str = "jeff_constant";
pub const ATTR_ARRAY_ZERO_WIDTH: &str = "jeff_array_zero_width";
pub const ATTR_ARRAY_ZERO_PRECISION: &str = "jeff_array_zero_precision";
pub const ATTR_FUNCTION_TARGET: &str = "jeff_func_target";
pub const ATTR_SWITCH_BRANCHES: &str = "jeff_scf_switch_branches";
pub const ATTR_SWITCH_DEFAULT: &str = "jeff_scf_switch_has_default";
pub const ATTR_FUNCTION_TYPE: &str = "jeff_function_type";
pub const ATTR_FUNCTION_NAME: &str = "jeff_function_name";
pub const ATTR_FUNCTION_NAME_INDEX: &str = "jeff_function_name_index";
pub const ATTR_FUNCTION_ID: &str = "jeff_function_id";
pub const ATTR_INPUT_IDS: &str = "jeff_input_ids";
pub const ATTR_OUTPUT_IDS: &str = "jeff_output_ids";
pub const ATTR_REGION_SOURCE_IDS: &str = "jeff_region_source_ids";
pub const ATTR_REGION_TARGET_IDS: &str = "jeff_region_target_ids";
pub const ATTR_VALUE_METADATA: &str = "jeff_value_metadata";
pub const ATTR_VALUE_TYPES: &str = "jeff_value_types";
pub const ATTR_DECL_INPUT_METADATA: &str = "jeff_decl_input_metadata";
pub const ATTR_DECL_OUTPUT_METADATA: &str = "jeff_decl_output_metadata";
pub const ATTR_MODULE_VERSION_MAJOR: &str = "jeff_module_version_major";
pub const ATTR_MODULE_VERSION_MINOR: &str = "jeff_module_version_minor";
pub const ATTR_MODULE_VERSION_PATCH: &str = "jeff_module_version_patch";
pub const ATTR_MODULE_STRINGS: &str = "jeff_module_strings";
pub const ATTR_MODULE_ENTRYPOINT: &str = "jeff_module_entrypoint";
pub const ATTR_MODULE_TOOL: &str = "jeff_module_tool";
pub const ATTR_MODULE_TOOL_VERSION: &str = "jeff_module_tool_version";

#[pliron_op(
    name = "jeff.yield",
    format,
    interfaces = [IsTerminatorInterface],
)]
pub struct YieldOp;

impl YieldOp {
    pub fn new(ctx: &mut Context, targets: Vec<Value>) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![],
            targets,
            vec![],
            0,
        );
        Self { op }
    }
}

impl Verify for YieldOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        if op.get_num_results() != 0 || op.regions().next().is_some() {
            return verify_err!(op.loc(), "JEFF yield must have no results or regions");
        }
        let input_ids = require_attr::<VecAttr>(&op, ATTR_INPUT_IDS)?;
        if input_ids.0.len() != op.get_num_operands() {
            return verify_err!(
                op.loc(),
                "JEFF yield value IDs do not match its operand count"
            );
        }
        let parent = op
            .get_parent_block()
            .ok_or_else(|| pliron::verify_error!(op.loc(), "JEFF yield is not in a block"))?;
        let target_ids = {
            let block = parent.deref(ctx);
            block
                .attributes
                .get::<VecAttr>(
                    &Identifier::try_from(ATTR_REGION_TARGET_IDS)
                        .expect("valid fixed JEFF attribute key"),
                )
                .cloned()
                .ok_or_else(|| {
                    pliron::verify_error!(op.loc(), "JEFF yield block has no target IDs")
                })?
        };
        if &target_ids != input_ids {
            return verify_err!(
                op.loc(),
                "JEFF yield IDs do not match the enclosing region targets"
            );
        }
        verify_metadata(&op)
    }
}

const PAYLOAD_ATTRIBUTE_KEYS: &[&str] = &[
    ATTR_GATE_CONTROL_QUBITS,
    ATTR_GATE_ADJOINT,
    ATTR_GATE_POWER,
    ATTR_CUSTOM_NAME,
    ATTR_CUSTOM_NAME_INDEX,
    ATTR_CUSTOM_QUBITS,
    ATTR_CUSTOM_PARAMS,
    ATTR_PPR_PAULIS,
    ATTR_CONSTANT,
    ATTR_ARRAY_ZERO_WIDTH,
    ATTR_ARRAY_ZERO_PRECISION,
    ATTR_FUNCTION_TARGET,
    ATTR_SWITCH_BRANCHES,
    ATTR_SWITCH_DEFAULT,
];

macro_rules! define_jeff_op {
    ($ty:ident, $name:literal, $kind:ident) => {
        #[pliron_op(name = $name, format)]
        pub struct $ty;

        impl $ty {
            pub fn new(
                ctx: &mut Context,
                operands: Vec<Value>,
                result_types: Vec<TypeHandle>,
                num_regions: usize,
            ) -> Self {
                let op = Operation::new(
                    ctx,
                    Self::get_concrete_op_info(),
                    result_types,
                    operands,
                    vec![],
                    num_regions,
                );
                Self { op }
            }

            pub const fn kind() -> JeffOpKind {
                JeffOpKind::$kind
            }
        }

        impl Verify for $ty {
            fn verify(&self, ctx: &Context) -> Result<()> {
                verify_jeff_operation(self, ctx, JeffOpKind::$kind)
            }
        }
    };
}

define_jeff_op!(QubitAllocOp, "jeff.qubit_alloc", QubitAlloc);
define_jeff_op!(QubitFreeOp, "jeff.qubit_free", QubitFree);
define_jeff_op!(QubitFreeZeroOp, "jeff.qubit_free_zero", QubitFreeZero);
define_jeff_op!(QubitMeasureOp, "jeff.qubit_measure", QubitMeasure);
define_jeff_op!(QubitMeasureNdOp, "jeff.qubit_measure_nd", QubitMeasureNd);
define_jeff_op!(QubitResetOp, "jeff.qubit_reset", QubitReset);
define_jeff_op!(GPhaseOp, "jeff.gphase", GPhase);
define_jeff_op!(IOp, "jeff.i", I);
define_jeff_op!(XOp, "jeff.x", X);
define_jeff_op!(YOp, "jeff.y", Y);
define_jeff_op!(ZOp, "jeff.z", Z);
define_jeff_op!(SOp, "jeff.s", S);
define_jeff_op!(TOp, "jeff.t", T);
define_jeff_op!(R1Op, "jeff.r1", R1);
define_jeff_op!(RxOp, "jeff.rx", Rx);
define_jeff_op!(RyOp, "jeff.ry", Ry);
define_jeff_op!(RzOp, "jeff.rz", Rz);
define_jeff_op!(HOp, "jeff.h", H);
define_jeff_op!(UOp, "jeff.u", U);
define_jeff_op!(SwapOp, "jeff.swap", Swap);
define_jeff_op!(PprOp, "jeff.ppr", Ppr);
define_jeff_op!(CustomOp, "jeff.custom", Custom);
define_jeff_op!(QuregAllocOp, "jeff.qureg_alloc", QuregAlloc);
define_jeff_op!(QuregFreeOp, "jeff.qureg_free", QuregFree);
define_jeff_op!(QuregFreeZeroOp, "jeff.qureg_free_zero", QuregFreeZero);
define_jeff_op!(
    QuregExtractIndexOp,
    "jeff.qureg_extract_index",
    QuregExtractIndex
);
define_jeff_op!(
    QuregInsertIndexOp,
    "jeff.qureg_insert_index",
    QuregInsertIndex
);
define_jeff_op!(
    QuregExtractSliceOp,
    "jeff.qureg_extract_slice",
    QuregExtractSlice
);
define_jeff_op!(
    QuregInsertSliceOp,
    "jeff.qureg_insert_slice",
    QuregInsertSlice
);
define_jeff_op!(QuregLengthOp, "jeff.qureg_length", QuregLength);
define_jeff_op!(QuregSplitOp, "jeff.qureg_split", QuregSplit);
define_jeff_op!(QuregJoinOp, "jeff.qureg_join", QuregJoin);
define_jeff_op!(QuregCreateOp, "jeff.qureg_create", QuregCreate);
define_jeff_op!(IntConstOp, "jeff.int_const", IntConst);
define_jeff_op!(IntAddOp, "jeff.int_add", IntAdd);
define_jeff_op!(IntSubOp, "jeff.int_sub", IntSub);
define_jeff_op!(IntMulOp, "jeff.int_mul", IntMul);
define_jeff_op!(IntDivSOp, "jeff.int_divs", IntDivS);
define_jeff_op!(IntDivUOp, "jeff.int_divu", IntDivU);
define_jeff_op!(IntPowOp, "jeff.int_pow", IntPow);
define_jeff_op!(IntNotOp, "jeff.int_not", IntNot);
define_jeff_op!(IntMinSOp, "jeff.int_mins", IntMinS);
define_jeff_op!(IntMinUOp, "jeff.int_minu", IntMinU);
define_jeff_op!(IntMaxSOp, "jeff.int_maxs", IntMaxS);
define_jeff_op!(IntMaxUOp, "jeff.int_maxu", IntMaxU);
define_jeff_op!(IntEqOp, "jeff.int_eq", IntEq);
define_jeff_op!(IntLtSOp, "jeff.int_lts", IntLtS);
define_jeff_op!(IntLteSOp, "jeff.int_ltes", IntLteS);
define_jeff_op!(IntLtUOp, "jeff.int_ltu", IntLtU);
define_jeff_op!(IntLteUOp, "jeff.int_lteu", IntLteU);
define_jeff_op!(IntAbsOp, "jeff.int_abs", IntAbs);
define_jeff_op!(IntRemSOp, "jeff.int_rems", IntRemS);
define_jeff_op!(IntRemUOp, "jeff.int_remu", IntRemU);
define_jeff_op!(IntShlOp, "jeff.int_shl", IntShl);
define_jeff_op!(IntShrOp, "jeff.int_shr", IntShr);
define_jeff_op!(IntExtSOp, "jeff.int_exts", IntExtS);
define_jeff_op!(IntExtUOp, "jeff.int_extu", IntExtU);
define_jeff_op!(IntTruncOp, "jeff.int_trunc", IntTrunc);
define_jeff_op!(IntToFloatSOp, "jeff.int_tofloats", IntToFloatS);
define_jeff_op!(IntToFloatUOp, "jeff.int_tofloatu", IntToFloatU);
define_jeff_op!(IntArrayConstOp, "jeff.int_array_const", IntArrayConst);
define_jeff_op!(IntArrayZeroOp, "jeff.int_array_zero", IntArrayZero);
define_jeff_op!(
    IntArrayGetIndexOp,
    "jeff.int_array_get_index",
    IntArrayGetIndex
);
define_jeff_op!(
    IntArraySetIndexOp,
    "jeff.int_array_set_index",
    IntArraySetIndex
);
define_jeff_op!(IntArrayLengthOp, "jeff.int_array_length", IntArrayLength);
define_jeff_op!(IntArrayCreateOp, "jeff.int_array_create", IntArrayCreate);
define_jeff_op!(IntBitAndOp, "jeff.int_bitand", IntBitAnd);
define_jeff_op!(IntBitOrOp, "jeff.int_bitor", IntBitOr);
define_jeff_op!(IntBitXorOp, "jeff.int_bitxor", IntBitXor);
define_jeff_op!(IntSelectOp, "jeff.int_select", IntSelect);
define_jeff_op!(FloatConstOp, "jeff.float_const", FloatConst);
define_jeff_op!(FloatAddOp, "jeff.float_add", FloatAdd);
define_jeff_op!(FloatSubOp, "jeff.float_sub", FloatSub);
define_jeff_op!(FloatMulOp, "jeff.float_mul", FloatMul);
define_jeff_op!(FloatDivOp, "jeff.float_div", FloatDiv);
define_jeff_op!(FloatPowOp, "jeff.float_pow", FloatPow);
define_jeff_op!(FloatEqOp, "jeff.float_eq", FloatEq);
define_jeff_op!(FloatLtOp, "jeff.float_lt", FloatLt);
define_jeff_op!(FloatLteOp, "jeff.float_lte", FloatLte);
define_jeff_op!(FloatSqrtOp, "jeff.float_sqrt", FloatSqrt);
define_jeff_op!(FloatAbsOp, "jeff.float_abs", FloatAbs);
define_jeff_op!(FloatCeilOp, "jeff.float_ceil", FloatCeil);
define_jeff_op!(FloatFloorOp, "jeff.float_floor", FloatFloor);
define_jeff_op!(FloatIsNanOp, "jeff.float_is_nan", FloatIsNan);
define_jeff_op!(FloatIsInfOp, "jeff.float_is_inf", FloatIsInf);
define_jeff_op!(FloatExpOp, "jeff.float_exp", FloatExp);
define_jeff_op!(FloatLogOp, "jeff.float_log", FloatLog);
define_jeff_op!(FloatSinOp, "jeff.float_sin", FloatSin);
define_jeff_op!(FloatCosOp, "jeff.float_cos", FloatCos);
define_jeff_op!(FloatTanOp, "jeff.float_tan", FloatTan);
define_jeff_op!(FloatAsinOp, "jeff.float_asin", FloatAsin);
define_jeff_op!(FloatAcosOp, "jeff.float_acos", FloatAcos);
define_jeff_op!(FloatAtanOp, "jeff.float_atan", FloatAtan);
define_jeff_op!(FloatAtan2Op, "jeff.float_atan2", FloatAtan2);
define_jeff_op!(FloatSinhOp, "jeff.float_sinh", FloatSinh);
define_jeff_op!(FloatCoshOp, "jeff.float_cosh", FloatCosh);
define_jeff_op!(FloatTanhOp, "jeff.float_tanh", FloatTanh);
define_jeff_op!(FloatAsinhOp, "jeff.float_asinh", FloatAsinh);
define_jeff_op!(FloatAcoshOp, "jeff.float_acosh", FloatAcosh);
define_jeff_op!(FloatAtanhOp, "jeff.float_atanh", FloatAtanh);
define_jeff_op!(FloatMaxOp, "jeff.float_max", FloatMax);
define_jeff_op!(FloatMinOp, "jeff.float_min", FloatMin);
define_jeff_op!(FloatSelectOp, "jeff.float_select", FloatSelect);
define_jeff_op!(FloatExtOp, "jeff.float_ext", FloatExt);
define_jeff_op!(FloatTruncOp, "jeff.float_trunc", FloatTrunc);
define_jeff_op!(FloatToSIntOp, "jeff.float_to_sint", FloatToSInt);
define_jeff_op!(FloatToUIntOp, "jeff.float_to_uint", FloatToUInt);
define_jeff_op!(FloatArrayConstOp, "jeff.float_array_const", FloatArrayConst);
define_jeff_op!(FloatArrayZeroOp, "jeff.float_array_zero", FloatArrayZero);
define_jeff_op!(
    FloatArrayGetIndexOp,
    "jeff.float_array_get_index",
    FloatArrayGetIndex
);
define_jeff_op!(
    FloatArraySetIndexOp,
    "jeff.float_array_set_index",
    FloatArraySetIndex
);
define_jeff_op!(
    FloatArrayLengthOp,
    "jeff.float_array_length",
    FloatArrayLength
);
define_jeff_op!(
    FloatArrayCreateOp,
    "jeff.float_array_create",
    FloatArrayCreate
);
define_jeff_op!(ScfSwitchOp, "jeff.scf_switch", ScfSwitch);
define_jeff_op!(ScfForOp, "jeff.scf_for", ScfFor);
define_jeff_op!(ScfWhileOp, "jeff.scf_while", ScfWhile);
define_jeff_op!(FuncCallOp, "jeff.func_call", FuncCall);

macro_rules! define_function_op {
    ($ty:ident, $name:literal, $regions:literal, [$($interfaces:tt)*]) => {
        #[pliron_op(name = $name, format, interfaces = [$($interfaces)*])]
        pub struct $ty;

        impl $ty {
            pub fn new(ctx: &mut Context) -> Self {
                let op = Operation::new(
                    ctx,
                    Self::get_concrete_op_info(),
                    vec![],
                    vec![],
                    vec![],
                    $regions,
                );
                Self { op }
            }
        }

        impl Verify for $ty {
            fn verify(&self, ctx: &Context) -> Result<()> {
                let op = self.get_operation().deref(ctx);
                if op.get_num_operands() != 0 || op.get_num_results() != 0 {
                    return verify_err!(
                        op.loc(),
                        "JEFF function operations have signatures represented by attributes"
                    );
                }
                require_attr::<TypeAttr>(&op, ATTR_FUNCTION_TYPE)?;
                let function_type = require_attr::<TypeAttr>(&op, ATTR_FUNCTION_TYPE)?.clone();
                let function_type: TypeHandle = function_type.into();
                if !function_type.deref(ctx).is::<FunctionType>() {
                    return verify_err!(
                        op.loc(),
                        "JEFF function signature must be a builtin.function type"
                    );
                }
                require_attr::<StringAttr>(&op, ATTR_FUNCTION_NAME)?;
                if get_attr(&op, ATTR_FUNCTION_NAME_INDEX).is_some() {
                    integer_attr_value(&op, ctx, ATTR_FUNCTION_NAME_INDEX, 16)?;
                }
                integer_attr_value(&op, ctx, ATTR_FUNCTION_ID, 16)?;
                if $regions == 0 {
                    require_attr::<VecAttr>(&op, ATTR_DECL_INPUT_METADATA)?;
                    require_attr::<VecAttr>(&op, ATTR_DECL_OUTPUT_METADATA)?;
                } else {
                    require_attr::<VecAttr>(&op, ATTR_VALUE_METADATA)?;
                    require_attr::<VecAttr>(&op, ATTR_VALUE_TYPES)?;
                    let signature_handle = function_type.deref(ctx);
                    let signature = signature_handle
                        .downcast_ref::<FunctionType>()
                        .expect("checked JEFF function signature");
                    let signature_args = signature.arg_types();
                    let signature_results = signature.res_types();
                    let block = op
                        .get_region(0)
                        .deref(ctx)
                        .get_head()
                        .ok_or_else(|| {
                            pliron::verify_error!(
                                op.loc(),
                                "JEFF function definition body has no block"
                            )
                        })?;
                    let argument_types = block
                        .deref(ctx)
                        .arguments()
                        .map(|value| value.get_type(ctx))
                        .collect::<Vec<_>>();
                    if argument_types != signature_args {
                        return verify_err!(
                            op.loc(),
                            "JEFF function block arguments do not match its signature"
                        );
                    }
                    let yield_op = block
                        .deref(ctx)
                        .get_tail()
                        .ok_or_else(|| {
                            pliron::verify_error!(
                                op.loc(),
                                "JEFF function definition body has no terminator"
                            )
                        })?;
                    if !Operation::is_op::<YieldOp>(yield_op, ctx) {
                        return verify_err!(
                            op.loc(),
                            "JEFF function body does not end in jeff.yield"
                        );
                    }
                    let result_types = yield_op
                        .deref(ctx)
                        .operand_types(ctx)
                        .collect::<Vec<_>>();
                    if result_types != signature_results {
                        return verify_err!(
                            op.loc(),
                            "JEFF function yield values do not match its signature"
                        );
                    }
                }
                if op.regions().count() != $regions {
                    return verify_err!(op.loc(), "JEFF function region count is invalid");
                }
                verify_metadata(&op)
            }
        }
    };
}

define_function_op!(
    FuncDeclOp,
    "jeff.func_decl",
    0,
    [NOpdsInterface<0>, NResultsInterface<0>, SymbolOpInterface]
);
define_function_op!(
    FuncDefOp,
    "jeff.func_def",
    1,
    [
        NOpdsInterface<0>,
        NResultsInterface<0>,
        OneRegionInterface,
        SingleBlockRegionInterface,
        IsolatedFromAboveInterface,
        SymbolOpInterface
    ]
);

pub(crate) fn new_operation(
    ctx: &mut Context,
    kind: JeffOpKind,
    operands: Vec<Value>,
    result_types: Vec<TypeHandle>,
    num_regions: usize,
) -> Option<Ptr<Operation>> {
    macro_rules! construct {
        ($($variant:ident => $ty:ident),+ $(,)?) => {
            match kind {
                $(JeffOpKind::$variant => {
                    Some($ty::new(ctx, operands, result_types, num_regions).get_operation())
                })+
                JeffOpKind::IntDiv
                | JeffOpKind::IntCmp
                | JeffOpKind::FloatCmp => None,
            }
        };
    }

    construct!(
        QubitAlloc => QubitAllocOp,
        QubitFree => QubitFreeOp,
        QubitFreeZero => QubitFreeZeroOp,
        QubitMeasure => QubitMeasureOp,
        QubitMeasureNd => QubitMeasureNdOp,
        QubitReset => QubitResetOp,
        GPhase => GPhaseOp,
        I => IOp,
        X => XOp,
        Y => YOp,
        Z => ZOp,
        S => SOp,
        T => TOp,
        R1 => R1Op,
        Rx => RxOp,
        Ry => RyOp,
        Rz => RzOp,
        H => HOp,
        U => UOp,
        Swap => SwapOp,
        Ppr => PprOp,
        Custom => CustomOp,
        QuregAlloc => QuregAllocOp,
        QuregFree => QuregFreeOp,
        QuregFreeZero => QuregFreeZeroOp,
        QuregExtractIndex => QuregExtractIndexOp,
        QuregInsertIndex => QuregInsertIndexOp,
        QuregExtractSlice => QuregExtractSliceOp,
        QuregInsertSlice => QuregInsertSliceOp,
        QuregLength => QuregLengthOp,
        QuregSplit => QuregSplitOp,
        QuregJoin => QuregJoinOp,
        QuregCreate => QuregCreateOp,
        IntConst => IntConstOp,
        IntAdd => IntAddOp,
        IntSub => IntSubOp,
        IntMul => IntMulOp,
        IntDivS => IntDivSOp,
        IntDivU => IntDivUOp,
        IntPow => IntPowOp,
        IntNot => IntNotOp,
        IntMinS => IntMinSOp,
        IntMinU => IntMinUOp,
        IntMaxS => IntMaxSOp,
        IntMaxU => IntMaxUOp,
        IntEq => IntEqOp,
        IntLtS => IntLtSOp,
        IntLteS => IntLteSOp,
        IntLtU => IntLtUOp,
        IntLteU => IntLteUOp,
        IntAbs => IntAbsOp,
        IntRemS => IntRemSOp,
        IntRemU => IntRemUOp,
        IntShl => IntShlOp,
        IntShr => IntShrOp,
        IntExtS => IntExtSOp,
        IntExtU => IntExtUOp,
        IntTrunc => IntTruncOp,
        IntToFloatS => IntToFloatSOp,
        IntToFloatU => IntToFloatUOp,
        IntArrayConst => IntArrayConstOp,
        IntArrayZero => IntArrayZeroOp,
        IntArrayGetIndex => IntArrayGetIndexOp,
        IntArraySetIndex => IntArraySetIndexOp,
        IntArrayLength => IntArrayLengthOp,
        IntArrayCreate => IntArrayCreateOp,
        IntBitAnd => IntBitAndOp,
        IntBitOr => IntBitOrOp,
        IntBitXor => IntBitXorOp,
        IntSelect => IntSelectOp,
        FloatConst => FloatConstOp,
        FloatAdd => FloatAddOp,
        FloatSub => FloatSubOp,
        FloatMul => FloatMulOp,
        FloatDiv => FloatDivOp,
        FloatPow => FloatPowOp,
        FloatEq => FloatEqOp,
        FloatLt => FloatLtOp,
        FloatLte => FloatLteOp,
        FloatSqrt => FloatSqrtOp,
        FloatAbs => FloatAbsOp,
        FloatCeil => FloatCeilOp,
        FloatFloor => FloatFloorOp,
        FloatIsNan => FloatIsNanOp,
        FloatIsInf => FloatIsInfOp,
        FloatExp => FloatExpOp,
        FloatLog => FloatLogOp,
        FloatSin => FloatSinOp,
        FloatCos => FloatCosOp,
        FloatTan => FloatTanOp,
        FloatAsin => FloatAsinOp,
        FloatAcos => FloatAcosOp,
        FloatAtan => FloatAtanOp,
        FloatAtan2 => FloatAtan2Op,
        FloatSinh => FloatSinhOp,
        FloatCosh => FloatCoshOp,
        FloatTanh => FloatTanhOp,
        FloatAsinh => FloatAsinhOp,
        FloatAcosh => FloatAcoshOp,
        FloatAtanh => FloatAtanhOp,
        FloatMax => FloatMaxOp,
        FloatMin => FloatMinOp,
        FloatSelect => FloatSelectOp,
        FloatExt => FloatExtOp,
        FloatTrunc => FloatTruncOp,
        FloatToSInt => FloatToSIntOp,
        FloatToUInt => FloatToUIntOp,
        FloatArrayConst => FloatArrayConstOp,
        FloatArrayZero => FloatArrayZeroOp,
        FloatArrayGetIndex => FloatArrayGetIndexOp,
        FloatArraySetIndex => FloatArraySetIndexOp,
        FloatArrayLength => FloatArrayLengthOp,
        FloatArrayCreate => FloatArrayCreateOp,
        ScfSwitch => ScfSwitchOp,
        ScfFor => ScfForOp,
        ScfWhile => ScfWhileOp,
        FuncCall => FuncCallOp,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Qubit,
    Qureg(Option<u32>),
    Int(u8),
    IntArray(u8, Option<u32>),
    Float(u8),
    FloatArray(u8, Option<u32>),
}

fn shape(ty: TypeHandle, ctx: &Context) -> Option<Shape> {
    let ty = ty.deref(ctx);
    if ty.is::<QubitType>() {
        Some(Shape::Qubit)
    } else if let Some(ty) = ty.downcast_ref::<QuregType>() {
        Some(Shape::Qureg((!ty.is_dynamic).then_some(ty.length)))
    } else if let Some(ty) = ty.downcast_ref::<IntType>() {
        Some(Shape::Int(ty.bits))
    } else if let Some(ty) = ty.downcast_ref::<IntArrayType>() {
        Some(Shape::IntArray(
            ty.bits,
            (!ty.is_dynamic).then_some(ty.length),
        ))
    } else if let Some(ty) = ty.downcast_ref::<FloatType>() {
        Some(Shape::Float(ty.bits))
    } else {
        ty.downcast_ref::<FloatArrayType>()
            .map(|ty| Shape::FloatArray(ty.bits, (!ty.is_dynamic).then_some(ty.length)))
    }
}

fn shapes(op: &Operation, ctx: &Context) -> Result<(Vec<Shape>, Vec<Shape>)> {
    let inputs = op
        .operand_types(ctx)
        .map(|ty| {
            shape(ty, ctx).ok_or_else(|| {
                pliron::verify_error!(op.loc(), "JEFF operation has a non-JEFF operand type")
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let outputs = op
        .result_types()
        .map(|ty| {
            shape(ty, ctx).ok_or_else(|| {
                pliron::verify_error!(op.loc(), "JEFF operation has a non-JEFF result type")
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((inputs, outputs))
}

fn arity(op: &Operation, inputs: usize, outputs: usize) -> Result<()> {
    if op.get_num_operands() == inputs && op.get_num_results() == outputs {
        return Ok(());
    }
    verify_err!(
        op.loc(),
        "JEFF operation expected {inputs} inputs and {outputs} outputs, got {} and {}",
        op.get_num_operands(),
        op.get_num_results()
    )
}

fn exact_shapes(
    op: &Operation,
    inputs: &[Shape],
    expected_inputs: &[Shape],
    outputs: &[Shape],
    expected_outputs: &[Shape],
) -> Result<()> {
    if inputs != expected_inputs || outputs != expected_outputs {
        return verify_err!(
            op.loc(),
            "JEFF operation signature is invalid: expected {expected_inputs:?} -> {expected_outputs:?}, got {inputs:?} -> {outputs:?}"
        );
    }
    Ok(())
}

fn integer_bits(value: Shape) -> Option<u8> {
    match value {
        Shape::Int(bits) => Some(bits),
        _ => None,
    }
}

fn float_bits(value: Shape) -> Option<u8> {
    match value {
        Shape::Float(bits) => Some(bits),
        _ => None,
    }
}

fn is_qureg(value: Shape) -> bool {
    matches!(value, Shape::Qureg(_))
}

fn verify_uniform_numeric(
    op: &Operation,
    inputs: &[Shape],
    outputs: &[Shape],
    integer: bool,
) -> Result<()> {
    let width = if integer {
        inputs.first().and_then(|shape| integer_bits(*shape))
    } else {
        inputs.first().and_then(|shape| float_bits(*shape))
    };
    let Some(width) = width else {
        return verify_err!(op.loc(), "JEFF numeric operation has no numeric input");
    };
    let expected = if integer {
        Shape::Int(width)
    } else {
        Shape::Float(width)
    };
    if inputs.iter().all(|shape| *shape == expected)
        && outputs.iter().all(|shape| *shape == expected)
    {
        return Ok(());
    }
    verify_err!(
        op.loc(),
        "JEFF numeric operands and results must have one width"
    )
}

fn get_attr<'a>(op: &'a Operation, key: &str) -> Option<&'a dyn Attribute> {
    let key = Identifier::try_from(key).expect("valid JEFF attribute key");
    op.attributes.0.get(&key).map(|attr| &**attr)
}

fn require_attr<'a, T: Attribute>(op: &'a Operation, key: &str) -> Result<&'a T> {
    get_attr(op, key)
        .and_then(|attr| attr.downcast_ref::<T>())
        .ok_or_else(|| {
            pliron::verify_error!(op.loc(), "JEFF operation requires typed attribute {key}")
        })
}

fn integer_attr_value(op: &Operation, ctx: &Context, key: &str, width: u32) -> Result<u64> {
    let attr = require_attr::<IntegerAttr>(op, key)?;
    let ty = attr.get_type().deref(ctx);
    if ty.width() != width {
        return verify_err!(
            op.loc(),
            "JEFF attribute {key} expected width {width}, got {}",
            ty.width()
        );
    }
    Ok(attr.value().to_u64())
}

fn verify_metadata(op: &Operation) -> Result<()> {
    if let Some(attr) = get_attr(op, ATTR_METADATA)
        && !attr.is::<VecAttr>()
    {
        return verify_err!(
            op.loc(),
            "JEFF metadata must be an ordered builtin.vec attribute"
        );
    }
    Ok(())
}

fn payload_attr_allowed(payload: JeffPayloadMapping, key: &str) -> bool {
    match payload {
        JeffPayloadMapping::None => false,
        JeffPayloadMapping::WellKnownGate => {
            matches!(
                key,
                ATTR_GATE_CONTROL_QUBITS | ATTR_GATE_ADJOINT | ATTR_GATE_POWER
            )
        }
        JeffPayloadMapping::CustomGate => matches!(
            key,
            ATTR_GATE_CONTROL_QUBITS
                | ATTR_GATE_ADJOINT
                | ATTR_GATE_POWER
                | ATTR_CUSTOM_NAME
                | ATTR_CUSTOM_NAME_INDEX
                | ATTR_CUSTOM_QUBITS
                | ATTR_CUSTOM_PARAMS
        ),
        JeffPayloadMapping::PauliProductRotation => matches!(
            key,
            ATTR_GATE_CONTROL_QUBITS | ATTR_GATE_ADJOINT | ATTR_GATE_POWER | ATTR_PPR_PAULIS
        ),
        JeffPayloadMapping::IntegerConstant
        | JeffPayloadMapping::IntegerArrayConstant
        | JeffPayloadMapping::FloatConstant
        | JeffPayloadMapping::FloatArrayConstant => key == ATTR_CONSTANT,
        JeffPayloadMapping::IntegerArrayZero => key == ATTR_ARRAY_ZERO_WIDTH,
        JeffPayloadMapping::FloatArrayZero => key == ATTR_ARRAY_ZERO_PRECISION,
        JeffPayloadMapping::FunctionCall => key == ATTR_FUNCTION_TARGET,
        JeffPayloadMapping::Switch => {
            matches!(key, ATTR_SWITCH_BRANCHES | ATTR_SWITCH_DEFAULT)
        }
        JeffPayloadMapping::For | JeffPayloadMapping::While => false,
    }
}

fn verify_payload(
    op: &Operation,
    ctx: &Context,
    kind: JeffOpKind,
    _inputs: &[Shape],
    outputs: &[Shape],
) -> Result<()> {
    let mapping = jeff_operation_mapping(kind);
    verify_metadata(op)?;
    for key in PAYLOAD_ATTRIBUTE_KEYS {
        if get_attr(op, key).is_some() && !payload_attr_allowed(mapping.payload, key) {
            return verify_err!(
                op.loc(),
                "JEFF payload attribute {key} is not valid for {}",
                kind.semantic_name()
            );
        }
    }
    if mapping.regions.is_empty() && op.regions().count() != 0 {
        return verify_err!(op.loc(), "JEFF operation does not allow nested regions");
    }
    match mapping.payload {
        JeffPayloadMapping::None => {}
        JeffPayloadMapping::IntegerConstant => {
            let [Shape::Int(bits)] = outputs else {
                return verify_err!(op.loc(), "JEFF integer constant has no integer result");
            };
            integer_attr_value(op, ctx, ATTR_CONSTANT, u32::from(*bits))?;
        }
        JeffPayloadMapping::FloatConstant => {
            let [Shape::Float(bits)] = outputs else {
                return verify_err!(op.loc(), "JEFF float constant has no float result");
            };
            let attr = get_attr(op, ATTR_CONSTANT).ok_or_else(|| {
                pliron::verify_error!(op.loc(), "JEFF float constant payload is required")
            })?;
            let matches_precision = match bits {
                32 => attr.is::<FPSingleAttr>(),
                64 => attr.is::<FPDoubleAttr>(),
                _ => false,
            };
            if !matches_precision {
                return verify_err!(
                    op.loc(),
                    "JEFF float constant payload precision does not match its result"
                );
            }
        }
        JeffPayloadMapping::IntegerArrayConstant => {
            let constant = require_attr::<VecAttr>(op, ATTR_CONSTANT)?;
            let [Shape::IntArray(bits, length)] = outputs else {
                return verify_err!(op.loc(), "JEFF integer array constant result is invalid");
            };
            if length.is_some_and(|length| length as usize != constant.0.len()) {
                return verify_err!(
                    op.loc(),
                    "JEFF integer array constant length does not match its static type"
                );
            }
            for value in &constant.0 {
                if !value
                    .downcast_ref::<IntegerAttr>()
                    .is_some_and(|value| value.get_type().deref(ctx).width() == u32::from(*bits))
                {
                    return verify_err!(
                        op.loc(),
                        "JEFF integer array constant contains a value with the wrong width"
                    );
                }
            }
        }
        JeffPayloadMapping::FloatArrayConstant => {
            let constant = require_attr::<VecAttr>(op, ATTR_CONSTANT)?;
            let [Shape::FloatArray(bits, length)] = outputs else {
                return verify_err!(op.loc(), "JEFF float array constant result is invalid");
            };
            if length.is_some_and(|length| length as usize != constant.0.len()) {
                return verify_err!(
                    op.loc(),
                    "JEFF float array constant length does not match its static type"
                );
            }
            for value in &constant.0 {
                if !(matches!(bits, 32) && value.is::<FPSingleAttr>())
                    && !(matches!(bits, 64) && value.is::<FPDoubleAttr>())
                {
                    return verify_err!(
                        op.loc(),
                        "JEFF float array constant contains a value with the wrong precision"
                    );
                }
            }
        }
        JeffPayloadMapping::IntegerArrayZero => {
            let width = integer_attr_value(op, ctx, ATTR_ARRAY_ZERO_WIDTH, 8)? as u8;
            if !matches!(width, 1 | 8 | 16 | 32 | 64)
                || !matches!(outputs, [Shape::IntArray(bits, _)] if *bits == width)
            {
                return verify_err!(
                    op.loc(),
                    "JEFF integer array zero width does not match its result"
                );
            }
        }
        JeffPayloadMapping::FloatArrayZero => {
            let precision = integer_attr_value(op, ctx, ATTR_ARRAY_ZERO_PRECISION, 8)? as u8;
            if !matches!(precision, 32 | 64)
                || !matches!(outputs, [Shape::FloatArray(bits, _)] if *bits == precision)
            {
                return verify_err!(
                    op.loc(),
                    "JEFF float array zero precision does not match its result"
                );
            }
        }
        JeffPayloadMapping::FunctionCall => {
            integer_attr_value(op, ctx, ATTR_FUNCTION_TARGET, 16)?;
        }
        JeffPayloadMapping::WellKnownGate
        | JeffPayloadMapping::CustomGate
        | JeffPayloadMapping::PauliProductRotation => {
            integer_attr_value(op, ctx, ATTR_GATE_CONTROL_QUBITS, 8)?;
            require_attr::<BoolAttr>(op, ATTR_GATE_ADJOINT)?;
            integer_attr_value(op, ctx, ATTR_GATE_POWER, 8)?;
            match mapping.payload {
                JeffPayloadMapping::CustomGate => {
                    if require_attr::<StringAttr>(op, ATTR_CUSTOM_NAME)?
                        .as_str()
                        .is_empty()
                    {
                        return verify_err!(op.loc(), "JEFF custom gate name is empty");
                    }
                    if get_attr(op, ATTR_CUSTOM_NAME_INDEX).is_some() {
                        integer_attr_value(op, ctx, ATTR_CUSTOM_NAME_INDEX, 16)?;
                    }
                    integer_attr_value(op, ctx, ATTR_CUSTOM_QUBITS, 8)?;
                    integer_attr_value(op, ctx, ATTR_CUSTOM_PARAMS, 8)?;
                }
                JeffPayloadMapping::PauliProductRotation => {
                    let paulis = require_attr::<StringAttr>(op, ATTR_PPR_PAULIS)?;
                    if paulis.as_str().is_empty()
                        || paulis
                            .as_str()
                            .chars()
                            .any(|value| !matches!(value, 'I' | 'X' | 'Y' | 'Z'))
                    {
                        return verify_err!(op.loc(), "JEFF PPR string is invalid");
                    }
                }
                _ => {}
            }
        }
        JeffPayloadMapping::Switch => {
            let branches = integer_attr_value(op, ctx, ATTR_SWITCH_BRANCHES, 32)?;
            let has_default = require_attr::<BoolAttr>(op, ATTR_SWITCH_DEFAULT)?;
            let expected = branches as usize + usize::from(bool::from(has_default.clone()));
            if op.regions().count() != expected {
                return verify_err!(
                    op.loc(),
                    "JEFF switch region count does not match its branch attributes"
                );
            }
        }
        JeffPayloadMapping::For => {
            if op.regions().count() != 1 {
                return verify_err!(op.loc(), "JEFF for requires one body region");
            }
        }
        JeffPayloadMapping::While => {
            if op.regions().count() != 2 {
                return verify_err!(op.loc(), "JEFF while requires before and after regions");
            }
        }
    }
    let _ = ctx;
    Ok(())
}

fn verify_jeff_operation<O: Op>(operation: &O, ctx: &Context, kind: JeffOpKind) -> Result<()> {
    let raw = operation.get_operation();
    let op = raw.deref(ctx);
    let (inputs, outputs) = shapes(&op, ctx)?;
    let mapping = jeff_operation_mapping(kind);
    verify_payload(&op, ctx, kind, &inputs, &outputs)?;

    match kind {
        JeffOpKind::QubitAlloc => arity(&op, 0, 1)
            .and_then(|_| exact_shapes(&op, &inputs, &[], &outputs, &[Shape::Qubit])),
        JeffOpKind::QubitFree | JeffOpKind::QubitFreeZero => arity(&op, 1, 0)
            .and_then(|_| exact_shapes(&op, &inputs, &[Shape::Qubit], &outputs, &[])),
        JeffOpKind::QubitMeasure => {
            exact_shapes(&op, &inputs, &[Shape::Qubit], &outputs, &[Shape::Int(1)])
        }
        JeffOpKind::QubitMeasureNd => exact_shapes(
            &op,
            &inputs,
            &[Shape::Qubit],
            &outputs,
            &[Shape::Qubit, Shape::Int(1)],
        ),
        JeffOpKind::QubitReset => {
            exact_shapes(&op, &inputs, &[Shape::Qubit], &outputs, &[Shape::Qubit])
        }
        JeffOpKind::GPhase
        | JeffOpKind::I
        | JeffOpKind::X
        | JeffOpKind::Y
        | JeffOpKind::Z
        | JeffOpKind::S
        | JeffOpKind::T
        | JeffOpKind::H
        | JeffOpKind::R1
        | JeffOpKind::Rx
        | JeffOpKind::Ry
        | JeffOpKind::Rz
        | JeffOpKind::U
        | JeffOpKind::Swap
        | JeffOpKind::Ppr
        | JeffOpKind::Custom => {
            let controls = require_attr::<IntegerAttr>(&op, ATTR_GATE_CONTROL_QUBITS)?
                .value()
                .to_u64() as usize;
            let (qubits, params) = match kind {
                JeffOpKind::GPhase => (0, 1),
                JeffOpKind::I
                | JeffOpKind::X
                | JeffOpKind::Y
                | JeffOpKind::Z
                | JeffOpKind::S
                | JeffOpKind::T
                | JeffOpKind::H => (1, 0),
                JeffOpKind::R1 | JeffOpKind::Rx | JeffOpKind::Ry | JeffOpKind::Rz => (1, 1),
                JeffOpKind::U => (1, 3),
                JeffOpKind::Swap => (2, 0),
                JeffOpKind::Ppr => {
                    let paulis = require_attr::<StringAttr>(&op, ATTR_PPR_PAULIS)?;
                    (paulis.as_str().chars().count(), 1)
                }
                JeffOpKind::Custom => (
                    require_attr::<IntegerAttr>(&op, ATTR_CUSTOM_QUBITS)?
                        .value()
                        .to_u64() as usize,
                    require_attr::<IntegerAttr>(&op, ATTR_CUSTOM_PARAMS)?
                        .value()
                        .to_u64() as usize,
                ),
                _ => unreachable!(),
            };
            arity(&op, qubits + controls + params, qubits + controls)?;
            if inputs[..qubits + controls]
                .iter()
                .all(|shape| *shape == Shape::Qubit)
                && outputs.iter().all(|shape| *shape == Shape::Qubit)
                && inputs[qubits + controls..]
                    .iter()
                    .all(|shape| matches!(shape, Shape::Float(_)))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF gate operand types are invalid")
            }
        }
        JeffOpKind::QuregAlloc => {
            if matches!(inputs.as_slice(), [Shape::Int(32)])
                && matches!(outputs.as_slice(), [Shape::Qureg(_)])
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg allocation signature is invalid")
            }
        }
        JeffOpKind::QuregFree | JeffOpKind::QuregFreeZero => {
            if matches!(inputs.as_slice(), [Shape::Qureg(_)]) && outputs.is_empty() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg free signature is invalid")
            }
        }
        JeffOpKind::QuregExtractIndex => {
            if matches!(inputs.as_slice(), [a, Shape::Int(32)] if is_qureg(*a))
                && matches!(outputs.as_slice(), [a, Shape::Qubit] if is_qureg(*a))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg extract-index signature is invalid")
            }
        }
        JeffOpKind::QuregInsertIndex => {
            if matches!(inputs.as_slice(), [a, Shape::Int(32), Shape::Qubit] if is_qureg(*a))
                && matches!(outputs.as_slice(), [a] if is_qureg(*a))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg insert-index signature is invalid")
            }
        }
        JeffOpKind::QuregExtractSlice => {
            if matches!(
                inputs.as_slice(),
                [a, Shape::Int(32), Shape::Int(32)] if is_qureg(*a)
            ) && matches!(outputs.as_slice(), [a, b] if is_qureg(*a) && is_qureg(*b))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg extract-slice signature is invalid")
            }
        }
        JeffOpKind::QuregInsertSlice => {
            if matches!(inputs.as_slice(), [a, Shape::Int(32), b] if is_qureg(*a) && is_qureg(*b))
                && matches!(outputs.as_slice(), [a] if is_qureg(*a))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg insert-slice signature is invalid")
            }
        }
        JeffOpKind::QuregLength => {
            if matches!(inputs.as_slice(), [a] if is_qureg(*a))
                && matches!(outputs.as_slice(), [a, Shape::Int(32)] if is_qureg(*a))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg length signature is invalid")
            }
        }
        JeffOpKind::QuregSplit => {
            if matches!(inputs.as_slice(), [a, Shape::Int(32)] if is_qureg(*a))
                && matches!(outputs.as_slice(), [a, b] if is_qureg(*a) && is_qureg(*b))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg split signature is invalid")
            }
        }
        JeffOpKind::QuregJoin => {
            if matches!(inputs.as_slice(), [a, b] if is_qureg(*a) && is_qureg(*b))
                && matches!(outputs.as_slice(), [a] if is_qureg(*a))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg join signature is invalid")
            }
        }
        JeffOpKind::QuregCreate => {
            if outputs
                .first()
                .is_some_and(|shape| matches!(shape, Shape::Qureg(_)))
                && outputs.len() == 1
                && inputs.iter().all(|shape| *shape == Shape::Qubit)
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF qureg create signature is invalid")
            }
        }
        JeffOpKind::IntConst => {
            arity(&op, 0, 1)?;
            if integer_bits(outputs[0]).is_some() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer constant result is not an integer")
            }
        }
        JeffOpKind::IntAdd
        | JeffOpKind::IntSub
        | JeffOpKind::IntMul
        | JeffOpKind::IntDivS
        | JeffOpKind::IntDivU
        | JeffOpKind::IntPow
        | JeffOpKind::IntBitAnd
        | JeffOpKind::IntBitOr
        | JeffOpKind::IntBitXor
        | JeffOpKind::IntMinS
        | JeffOpKind::IntMinU
        | JeffOpKind::IntMaxS
        | JeffOpKind::IntMaxU
        | JeffOpKind::IntRemS
        | JeffOpKind::IntRemU
        | JeffOpKind::IntShl
        | JeffOpKind::IntShr => {
            arity(&op, 2, 1)?;
            verify_uniform_numeric(&op, &inputs, &outputs, true)
        }
        JeffOpKind::IntNot | JeffOpKind::IntAbs => {
            arity(&op, 1, 1)?;
            verify_uniform_numeric(&op, &inputs, &outputs, true)
        }
        JeffOpKind::IntEq
        | JeffOpKind::IntLtS
        | JeffOpKind::IntLteS
        | JeffOpKind::IntLtU
        | JeffOpKind::IntLteU => {
            arity(&op, 2, 1)?;
            if integer_bits(inputs[0]).is_some()
                && inputs[0] == inputs[1]
                && outputs == [Shape::Int(1)]
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer predicate signature is invalid")
            }
        }
        JeffOpKind::IntSelect => {
            arity(&op, 3, 1)?;
            if inputs[0] == Shape::Int(1)
                && inputs[1] == inputs[2]
                && outputs[0] == inputs[1]
                && integer_bits(inputs[1]).is_some()
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer select signature is invalid")
            }
        }
        JeffOpKind::IntExtS | JeffOpKind::IntExtU | JeffOpKind::IntTrunc => {
            arity(&op, 1, 1)?;
            match (integer_bits(inputs[0]), integer_bits(outputs[0])) {
                (Some(input), Some(output))
                    if (kind == JeffOpKind::IntTrunc && output < input)
                        || (kind != JeffOpKind::IntTrunc && output > input) =>
                {
                    Ok(())
                }
                _ => verify_err!(op.loc(), "JEFF integer conversion widths are invalid"),
            }
        }
        JeffOpKind::IntToFloatS | JeffOpKind::IntToFloatU => {
            arity(&op, 1, 1)?;
            if integer_bits(inputs[0]).is_some() && float_bits(outputs[0]).is_some() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF int-to-float signature is invalid")
            }
        }
        JeffOpKind::IntArrayConst => {
            if matches!(outputs.as_slice(), [Shape::IntArray(_, _)]) && inputs.is_empty() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer-array constant signature is invalid")
            }
        }
        JeffOpKind::IntArrayZero => {
            if matches!(inputs.as_slice(), [Shape::Int(32)])
                && matches!(outputs.as_slice(), [Shape::IntArray(_, _)])
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer-array zero signature is invalid")
            }
        }
        JeffOpKind::IntArrayGetIndex => match (inputs.as_slice(), outputs.as_slice()) {
            ([Shape::IntArray(bits, _), Shape::Int(32)], [Shape::Int(out_bits)])
                if bits == out_bits =>
            {
                Ok(())
            }
            _ => verify_err!(op.loc(), "JEFF integer-array get signature is invalid"),
        },
        JeffOpKind::IntArraySetIndex => match (inputs.as_slice(), outputs.as_slice()) {
            (
                [
                    Shape::IntArray(bits, len),
                    Shape::Int(32),
                    Shape::Int(value_bits),
                ],
                [Shape::IntArray(out_bits, out_len)],
            ) if bits == value_bits && bits == out_bits && len == out_len => Ok(()),
            _ => verify_err!(op.loc(), "JEFF integer-array set signature is invalid"),
        },
        JeffOpKind::IntArrayLength => exact_shapes(
            &op,
            &inputs,
            &[Shape::IntArray(1, None)],
            &outputs,
            &[Shape::Int(32)],
        )
        .or_else(|_| {
            if matches!(inputs.as_slice(), [Shape::IntArray(_, _)]) && outputs == [Shape::Int(32)] {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer-array length signature is invalid")
            }
        }),
        JeffOpKind::IntArrayCreate => {
            if let [Shape::IntArray(bits, _)] = outputs.as_slice()
                && inputs.iter().all(|shape| *shape == Shape::Int(*bits))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF integer-array create signature is invalid")
            }
        }
        JeffOpKind::FloatConst => {
            arity(&op, 0, 1)?;
            if float_bits(outputs[0]).is_some() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float constant result is not a float")
            }
        }
        JeffOpKind::FloatAdd
        | JeffOpKind::FloatSub
        | JeffOpKind::FloatMul
        | JeffOpKind::FloatDiv
        | JeffOpKind::FloatPow
        | JeffOpKind::FloatAtan2
        | JeffOpKind::FloatMax
        | JeffOpKind::FloatMin => {
            arity(&op, 2, 1)?;
            verify_uniform_numeric(&op, &inputs, &outputs, false)
        }
        JeffOpKind::FloatSqrt
        | JeffOpKind::FloatAbs
        | JeffOpKind::FloatCeil
        | JeffOpKind::FloatFloor
        | JeffOpKind::FloatExp
        | JeffOpKind::FloatLog
        | JeffOpKind::FloatSin
        | JeffOpKind::FloatCos
        | JeffOpKind::FloatTan
        | JeffOpKind::FloatAsin
        | JeffOpKind::FloatAcos
        | JeffOpKind::FloatAtan
        | JeffOpKind::FloatSinh
        | JeffOpKind::FloatCosh
        | JeffOpKind::FloatTanh
        | JeffOpKind::FloatAsinh
        | JeffOpKind::FloatAcosh
        | JeffOpKind::FloatAtanh => {
            arity(&op, 1, 1)?;
            verify_uniform_numeric(&op, &inputs, &outputs, false)
        }
        JeffOpKind::FloatEq | JeffOpKind::FloatLt | JeffOpKind::FloatLte => {
            arity(&op, 2, 1)?;
            if float_bits(inputs[0]).is_some()
                && inputs[0] == inputs[1]
                && outputs == [Shape::Int(1)]
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float predicate signature is invalid")
            }
        }
        JeffOpKind::FloatIsNan | JeffOpKind::FloatIsInf => {
            arity(&op, 1, 1)?;
            if float_bits(inputs[0]).is_some() && outputs == [Shape::Int(1)] {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float test signature is invalid")
            }
        }
        JeffOpKind::FloatSelect => {
            arity(&op, 3, 1)?;
            if inputs[0] == Shape::Int(1)
                && inputs[1] == inputs[2]
                && outputs[0] == inputs[1]
                && float_bits(inputs[1]).is_some()
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float select signature is invalid")
            }
        }
        JeffOpKind::FloatExt | JeffOpKind::FloatTrunc => {
            arity(&op, 1, 1)?;
            match (float_bits(inputs[0]), float_bits(outputs[0])) {
                (Some(input), Some(output))
                    if (kind == JeffOpKind::FloatTrunc && output < input)
                        || (kind != JeffOpKind::FloatTrunc && output > input) =>
                {
                    Ok(())
                }
                _ => verify_err!(op.loc(), "JEFF float conversion widths are invalid"),
            }
        }
        JeffOpKind::FloatToSInt | JeffOpKind::FloatToUInt => {
            arity(&op, 1, 1)?;
            if float_bits(inputs[0]).is_some() && integer_bits(outputs[0]).is_some() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float-to-int signature is invalid")
            }
        }
        JeffOpKind::FloatArrayConst => {
            if matches!(outputs.as_slice(), [Shape::FloatArray(_, _)]) && inputs.is_empty() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float-array constant signature is invalid")
            }
        }
        JeffOpKind::FloatArrayZero => {
            if matches!(inputs.as_slice(), [Shape::Int(32)])
                && matches!(outputs.as_slice(), [Shape::FloatArray(_, _)])
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float-array zero signature is invalid")
            }
        }
        JeffOpKind::FloatArrayGetIndex => match (inputs.as_slice(), outputs.as_slice()) {
            ([Shape::FloatArray(bits, _), Shape::Int(32)], [Shape::Float(out_bits)])
                if bits == out_bits =>
            {
                Ok(())
            }
            _ => verify_err!(op.loc(), "JEFF float-array get signature is invalid"),
        },
        JeffOpKind::FloatArraySetIndex => match (inputs.as_slice(), outputs.as_slice()) {
            (
                [
                    Shape::FloatArray(bits, len),
                    Shape::Int(32),
                    Shape::Float(value_bits),
                ],
                [Shape::FloatArray(out_bits, out_len)],
            ) if bits == value_bits && bits == out_bits && len == out_len => Ok(()),
            _ => verify_err!(op.loc(), "JEFF float-array set signature is invalid"),
        },
        JeffOpKind::FloatArrayLength => {
            if matches!(inputs.as_slice(), [Shape::FloatArray(_, _)]) && outputs == [Shape::Int(32)]
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float-array length signature is invalid")
            }
        }
        JeffOpKind::FloatArrayCreate => {
            if let [Shape::FloatArray(bits, _)] = outputs.as_slice()
                && inputs.iter().all(|shape| *shape == Shape::Float(*bits))
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF float-array create signature is invalid")
            }
        }
        JeffOpKind::FuncCall => {
            if require_attr::<IntegerAttr>(&op, ATTR_FUNCTION_TARGET).is_ok() {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF function call has no target")
            }
        }
        JeffOpKind::ScfSwitch => {
            if inputs
                .first()
                .is_some_and(|shape| integer_bits(*shape).is_some())
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF switch requires an integer selector")
            }
        }
        JeffOpKind::ScfFor => {
            if inputs.len() >= 3
                && inputs[..3]
                    .iter()
                    .all(|shape| integer_bits(*shape).is_some())
                && inputs[3..] == outputs
            {
                Ok(())
            } else {
                verify_err!(op.loc(), "JEFF for loop signature is invalid")
            }
        }
        JeffOpKind::ScfWhile => Ok(()),
        _ if mapping.compatibility_alias => {
            verify_err!(op.loc(), "compatibility aliases are not Pliron operations")
        }
        _ => unreachable!("every canonical operation needs a signature verifier"),
    }
}

macro_rules! register_ops {
    ($ctx:expr; $($op:ty),+ $(,)?) => {
        0usize $(+ {
            <$op>::register($ctx);
            1usize
        })+
    };
}

pub(crate) fn register_all_jeff_ops(ctx: &mut Context) -> usize {
    register_ops!(
        ctx;
        QubitAllocOp, QubitFreeOp, QubitFreeZeroOp, QubitMeasureOp, QubitMeasureNdOp,
        QubitResetOp, GPhaseOp, IOp, XOp, YOp, ZOp, SOp, TOp, R1Op, RxOp, RyOp, RzOp,
        HOp, UOp, SwapOp, PprOp, CustomOp,
        QuregAllocOp, QuregFreeOp, QuregFreeZeroOp, QuregExtractIndexOp,
        QuregInsertIndexOp, QuregExtractSliceOp, QuregInsertSliceOp, QuregLengthOp,
        QuregSplitOp, QuregJoinOp, QuregCreateOp,
        IntConstOp, IntAddOp, IntSubOp, IntMulOp, IntDivSOp, IntDivUOp, IntPowOp,
        IntNotOp, IntMinSOp, IntMinUOp, IntMaxSOp, IntMaxUOp, IntEqOp, IntLtSOp,
        IntLteSOp, IntLtUOp, IntLteUOp, IntAbsOp, IntRemSOp, IntRemUOp, IntShlOp,
        IntShrOp, IntExtSOp, IntExtUOp, IntTruncOp, IntToFloatSOp, IntToFloatUOp,
        IntArrayConstOp, IntArrayZeroOp, IntArrayGetIndexOp, IntArraySetIndexOp,
        IntArrayLengthOp, IntArrayCreateOp, IntBitAndOp, IntBitOrOp, IntBitXorOp,
        IntSelectOp,
        FloatConstOp, FloatAddOp, FloatSubOp, FloatMulOp, FloatDivOp, FloatPowOp,
        FloatEqOp, FloatLtOp, FloatLteOp, FloatSqrtOp, FloatAbsOp, FloatCeilOp,
        FloatFloorOp, FloatIsNanOp, FloatIsInfOp, FloatExpOp, FloatLogOp, FloatSinOp,
        FloatCosOp, FloatTanOp, FloatAsinOp, FloatAcosOp, FloatAtanOp, FloatAtan2Op,
        FloatSinhOp, FloatCoshOp, FloatTanhOp, FloatAsinhOp, FloatAcoshOp, FloatAtanhOp,
        FloatMaxOp, FloatMinOp, FloatSelectOp, FloatExtOp, FloatTruncOp, FloatToSIntOp,
        FloatToUIntOp, FloatArrayConstOp, FloatArrayZeroOp, FloatArrayGetIndexOp,
        FloatArraySetIndexOp, FloatArrayLengthOp, FloatArrayCreateOp,
        ScfSwitchOp, ScfForOp, ScfWhileOp, FuncCallOp, FuncDeclOp, FuncDefOp,
        YieldOp,
    )
}

#[cfg(test)]
mod tests {
    use pliron::{
        attribute::Attribute,
        basic_block::BasicBlock,
        builtin::{
            attributes::{BoolAttr, FPSingleAttr, IntegerAttr, StringAttr, TypeAttr},
            types::{FunctionType, IntegerType, Signedness},
        },
        common_traits::Verify,
        context::Context,
        derive::pliron_op,
        identifier::Identifier,
        op::Op,
        operation::Operation,
        r#type::TypeHandle,
        utils::apint::{APInt, bw},
        value::Value,
    };

    use super::*;
    use crate::{
        dialect::register_jeff_dialect,
        types::{FloatPrecision, QubitType},
    };

    #[pliron_op(name = "test.jeff_source", format, verifier = "succ")]
    struct SourceOp;

    impl SourceOp {
        fn values(ctx: &mut Context, types: Vec<TypeHandle>) -> Vec<Value> {
            let op = Operation::new(ctx, Self::get_concrete_op_info(), types, vec![], vec![], 0);
            op.deref(ctx).results().collect()
        }
    }

    fn uint_attr(ctx: &Context, width: u32, value: u64) -> IntegerAttr {
        IntegerAttr::new(
            IntegerType::get(ctx, width, Signedness::Unsigned),
            APInt::from_u64(value, bw(width as usize)),
        )
    }

    fn set_attr<T: Attribute>(op: &impl Op, ctx: &Context, key: &str, value: T) {
        op.get_operation().deref_mut(ctx).attributes.set(
            Identifier::try_from(key).expect("valid test attribute key"),
            value,
        );
    }

    fn qubit(ctx: &Context) -> TypeHandle {
        QubitType::get(ctx).into()
    }

    fn integer(ctx: &Context, bits: u8) -> TypeHandle {
        IntType::get(ctx, bits).into()
    }

    fn float(ctx: &Context, precision: FloatPrecision) -> TypeHandle {
        FloatType::get(ctx, precision.bits()).into()
    }

    fn set_gate_attrs(op: &impl Op, ctx: &Context, controls: u64, power: u64) {
        set_attr(
            op,
            ctx,
            ATTR_GATE_CONTROL_QUBITS,
            uint_attr(ctx, 8, controls),
        );
        set_attr(op, ctx, ATTR_GATE_ADJOINT, BoolAttr::new(false));
        set_attr(op, ctx, ATTR_GATE_POWER, uint_attr(ctx, 8, power));
    }

    #[test]
    fn registration_covers_every_canonical_mapping_and_function_shape() {
        let mut ctx = Context::new();
        let count = register_all_jeff_ops(&mut ctx);
        assert_eq!(count, 117 + 3);
        assert_eq!(register_all_jeff_ops(&mut ctx), 117 + 3);
    }

    #[test]
    fn qubit_gate_verifier_checks_signature_payload_and_controls() {
        let mut ctx = Context::new();
        register_jeff_dialect(&mut ctx);
        let qubit_ty = qubit(&ctx);
        let values = SourceOp::values(&mut ctx, vec![qubit_ty, qubit_ty]);
        let op = SwapOp::new(&mut ctx, values.clone(), vec![qubit_ty, qubit_ty], 0);
        set_gate_attrs(&op, &ctx, 0, 1);
        assert!(op.verify(&ctx).is_ok());

        set_attr(&op, &ctx, ATTR_GATE_CONTROL_QUBITS, uint_attr(&ctx, 8, 1));
        assert!(op.verify(&ctx).is_err());

        let missing_payload = XOp::new(&mut ctx, vec![values[0]], vec![qubit_ty], 0);
        assert!(missing_payload.verify(&ctx).is_err());

        let invalid_region = XOp::new(&mut ctx, vec![values[0]], vec![qubit_ty], 1);
        set_gate_attrs(&invalid_region, &ctx, 0, 1);
        assert!(invalid_region.verify(&ctx).is_err());
    }

    #[test]
    fn custom_and_ppr_verifiers_validate_payload_counts() {
        let mut ctx = Context::new();
        let qubit_ty = qubit(&ctx);
        let float_ty = float(&ctx, FloatPrecision::Float64);
        let values = SourceOp::values(&mut ctx, vec![qubit_ty, qubit_ty, float_ty]);
        let custom = CustomOp::new(&mut ctx, values.clone(), vec![qubit_ty, qubit_ty], 0);
        set_gate_attrs(&custom, &ctx, 1, 1);
        set_attr(
            &custom,
            &ctx,
            ATTR_CUSTOM_NAME,
            StringAttr::new("custom".to_string()),
        );
        set_attr(
            &custom,
            &ctx,
            ATTR_CUSTOM_NAME_INDEX,
            uint_attr(&ctx, 16, 0),
        );
        set_attr(&custom, &ctx, ATTR_CUSTOM_QUBITS, uint_attr(&ctx, 8, 1));
        set_attr(&custom, &ctx, ATTR_CUSTOM_PARAMS, uint_attr(&ctx, 8, 1));
        assert!(custom.verify(&ctx).is_ok());

        let ppr = PprOp::new(&mut ctx, values.clone(), vec![qubit_ty, qubit_ty], 0);
        set_gate_attrs(&ppr, &ctx, 1, 1);
        set_attr(
            &ppr,
            &ctx,
            ATTR_PPR_PAULIS,
            StringAttr::new("X".to_string()),
        );
        assert!(ppr.verify(&ctx).is_ok());
        set_attr(
            &ppr,
            &ctx,
            ATTR_PPR_PAULIS,
            StringAttr::new("A".to_string()),
        );
        assert!(ppr.verify(&ctx).is_err());
    }

    #[test]
    fn constant_verifiers_check_payload_type_width_and_precision() {
        let mut ctx = Context::new();
        let integer_ty = integer(&ctx, 8);
        let integer = IntConstOp::new(&mut ctx, vec![], vec![integer_ty], 0);
        set_attr(&integer, &ctx, ATTR_CONSTANT, uint_attr(&ctx, 8, 42));
        assert!(integer.verify(&ctx).is_ok());
        set_attr(&integer, &ctx, ATTR_CONSTANT, uint_attr(&ctx, 16, 42));
        assert!(integer.verify(&ctx).is_err());

        let float_ty = float(&ctx, FloatPrecision::Float32);
        let float_op = FloatConstOp::new(&mut ctx, vec![], vec![float_ty], 0);
        set_attr(
            &float_op,
            &ctx,
            ATTR_CONSTANT,
            FPSingleAttr::from(f32::from_bits(0x7fc0_1234)),
        );
        assert!(float_op.verify(&ctx).is_ok());
    }

    #[test]
    fn numeric_and_array_verifiers_reject_shape_mismatches() {
        let mut ctx = Context::new();
        let integer8 = integer(&ctx, 8);
        let values = SourceOp::values(&mut ctx, vec![integer8, integer8]);
        let add = IntAddOp::new(&mut ctx, values.clone(), vec![integer8], 0);
        assert!(add.verify(&ctx).is_ok());
        set_attr(&add, &ctx, ATTR_CONSTANT, uint_attr(&ctx, 8, 1));
        assert!(add.verify(&ctx).is_err());

        let integer16 = integer(&ctx, 16);
        let bad = IntAddOp::new(&mut ctx, values, vec![integer16], 0);
        assert!(bad.verify(&ctx).is_err());

        let array = IntArrayType::get(&ctx, 8, 2, false);
        let integer32 = integer(&ctx, 32);
        let values = SourceOp::values(&mut ctx, vec![array.into(), integer32, integer8]);
        let set = IntArraySetIndexOp::new(&mut ctx, values, vec![array.into()], 0);
        assert!(set.verify(&ctx).is_ok());
    }

    #[test]
    fn scf_and_function_verifiers_require_typed_attributes_and_regions() {
        let mut ctx = Context::new();
        let integer32 = integer(&ctx, 32);
        let selector = SourceOp::values(&mut ctx, vec![integer32])[0];
        let switch = ScfSwitchOp::new(&mut ctx, vec![selector], vec![], 1);
        set_attr(&switch, &ctx, ATTR_SWITCH_BRANCHES, uint_attr(&ctx, 32, 1));
        set_attr(&switch, &ctx, ATTR_SWITCH_DEFAULT, BoolAttr::new(false));
        assert!(switch.verify(&ctx).is_ok());
        set_attr(&switch, &ctx, ATTR_SWITCH_DEFAULT, BoolAttr::new(true));
        assert!(switch.verify(&ctx).is_err());

        let function = FuncDefOp::new(&mut ctx);
        function.set_symbol_name(
            &mut ctx,
            Identifier::try_from("func_0").expect("valid generated symbol"),
        );
        let qubit_ty = qubit(&ctx);
        let signature = FunctionType::get(&ctx, vec![qubit_ty], vec![]);
        let body = function.get_operation().deref(&ctx).get_region(0);
        let block = BasicBlock::new(
            &mut ctx,
            Some(Identifier::try_from("entry").unwrap()),
            vec![qubit_ty],
        );
        block.insert_at_front(body, &ctx);
        block.deref_mut(&ctx).attributes.set(
            Identifier::try_from(ATTR_REGION_TARGET_IDS).unwrap(),
            VecAttr::new(vec![]),
        );
        let yield_op = YieldOp::new(&mut ctx, vec![]);
        set_attr(&yield_op, &ctx, ATTR_INPUT_IDS, VecAttr::new(vec![]));
        set_attr(&yield_op, &ctx, ATTR_OUTPUT_IDS, VecAttr::new(vec![]));
        yield_op.get_operation().insert_at_back(block, &ctx);
        set_attr(
            &function,
            &ctx,
            ATTR_FUNCTION_TYPE,
            TypeAttr::new(signature.into()),
        );
        set_attr(
            &function,
            &ctx,
            ATTR_FUNCTION_NAME,
            StringAttr::new("main".to_string()),
        );
        set_attr(
            &function,
            &ctx,
            ATTR_FUNCTION_NAME_INDEX,
            uint_attr(&ctx, 16, 0),
        );
        set_attr(&function, &ctx, ATTR_FUNCTION_ID, uint_attr(&ctx, 16, 0));
        set_attr(&function, &ctx, ATTR_METADATA, VecAttr::new(vec![]));
        set_attr(&function, &ctx, ATTR_VALUE_METADATA, VecAttr::new(vec![]));
        set_attr(&function, &ctx, ATTR_VALUE_TYPES, VecAttr::new(vec![]));
        assert!(function.verify(&ctx).is_ok());
    }

    #[test]
    fn every_canonical_operation_rejects_wrong_arity_or_payload() {
        let mut ctx = Context::new();
        for kind in crate::mapping::CANONICAL_OPERATION_KINDS {
            let operation = new_operation(&mut ctx, *kind, vec![], vec![], 0);
            let operation =
                operation.expect("canonical kind must have a concrete Pliron operation");
            let verified = Operation::get_op_dyn(operation, &ctx).verify(&ctx);
            assert!(
                verified.is_err(),
                "{:?} unexpectedly accepted an empty untyped Pliron operation",
                kind
            );
        }
    }
}
