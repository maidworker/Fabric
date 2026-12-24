use super::*;

use cranelift_codegen::isa;
use cranelift_module::{DataDescription, DataId};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::bytecode::Program;

pub const RUNTIME_OBJECT: &[u8] = include_bytes!("kernel/rt.o");

pub struct Options {
    pub max_depth: u32,
    pub no_entry: bool,
    pub max_frame: Option<u32>,
    pub capture_ir: bool,
}

pub struct Built {
    pub object: Vec<u8>,
    pub entry: Option<String>,
    pub placements: Vec<(String, String)>,
    pub map: String,
    pub clif: String,
}

#[derive(Clone)]
struct Root {
    function: Name,
    symbol: String,
    interrupt: Option<usize>,
}

fn attr<'f>(function: &'f Function, name: &str) -> Option<&'f crate::bytecode::Attr> {
    function.attrs.iter().find(|attr| &*attr.name == name)
}

fn literals_before(function: &Function, native_name: &str) -> Vec<Rc<str>> {
    let mut found = Vec::new();
    let mut last: Option<Rc<str>> = None;
    for op in &function.code {
        match op {
            Op::Const(Value::Text(text)) => last = Some(text.clone()),
            Op::CallNative(native, _) if native.name() == native_name => {
                if let Some(text) = last.take() {
                    found.push(text);
                }
            }
            _ => {}
        }
    }
    found
}

fn inline_thunk(source: &str) -> Result<Vec<u8>, String> {
    let body = crate::asm::assemble(source)?;
    let mut code: Vec<u8> = vec![0x50, 0x51, 0x52, 0x53, 0x55, 0x56, 0x57];
    for register in 8u8..16 {
        code.extend_from_slice(&[0x41, 0x50 + (register & 7)]);
    }
    code.push(0x9C);
    code.extend_from_slice(&body);
    code.push(0x9D);
    for register in (8u8..16).rev() {
        code.extend_from_slice(&[0x41, 0x58 + (register & 7)]);
    }
    code.extend_from_slice(&[0x5F, 0x5E, 0x5D, 0x5B, 0x5A, 0x59, 0x58, 0xC3]);
    Ok(code)
}

fn initial_values(main: &Function) -> HashMap<Name, f64> {
    let mut values = HashMap::new();
    let mut at = 0;
    while at + 1 < main.code.len() {
        match (&main.code[at], &main.code[at + 1]) {
            (Op::Const(Value::Num(n)), Op::Store(Scope::Global, name, _)) => {
                values.insert(name.clone(), *n);
                at += 2;
            }
            (Op::Const(Value::Bool(flag)), Op::Store(Scope::Global, name, _)) => {
                values.insert(name.clone(), f64::from(u8::from(*flag)));
                at += 2;
            }
            _ => break,
        }
    }
    values
}

pub fn compile(program: &Program, options: &Options) -> Result<Built, Vec<String>> {
    let _mode = ModeGuard::set(true);
    let functions: Vec<&Rc<Function>> = program.functions.values().collect();
    let mut sources: Vec<&Function> = vec![&*program.main];
    sources.extend(functions.iter().map(|function| &***function));
    let hints = global_hints(&sources);
    let planned = plan(&functions, &hints, &HashSet::new(), true);
    let Planned { sigs, plans, rejected, .. } = planned;
    let mut errors: Vec<String> = Vec::new();

    let mut roots: Vec<Root> = Vec::new();
    let mut panic_handler: Option<Name> = None;
    let mut vectors: HashMap<usize, Name> = HashMap::new();
    let mut inits: Vec<Name> = Vec::new();
    let mut entry: Option<String> = None;
    for function in &functions {
        if let Some(attr) = attr(function, "entry") {
            let symbol = attr.arg.as_deref().unwrap_or("_start").to_string();
            if entry.is_some() {
                errors.push(format!("E0641: more than one `@entry` function (`{}`)", function.name));
            }
            entry = Some(symbol.clone());
            roots.push(Root { function: function.name.clone(), symbol, interrupt: None });
        }
        if let Some(attr) = attr(function, "export") {
            let symbol = attr.arg.as_deref().unwrap_or(&function.name).to_string();
            roots.push(Root { function: function.name.clone(), symbol, interrupt: None });
        }
        if let Some(attr) = attr(function, "interrupt") {
            match attr.arg.as_deref().and_then(|text| text.parse::<usize>().ok()).filter(|vector| *vector < 256) {
                Some(vector) => {
                    if let Some(other) = vectors.insert(vector, function.name.clone()) {
                        errors.push(format!("E0641: `{}` and `{other}` both handle interrupt vector {vector}", function.name));
                    }
                    roots.push(Root { function: function.name.clone(), symbol: format!("fabric_isr_handler_{vector}"), interrupt: Some(vector) });
                }
                None => errors.push(format!("E0641: `@interrupt` on `{}` needs a vector number: `@interrupt(\"14\")`", function.name)),
            }
        }
        if attr(function, "init").is_some() {
            roots.push(Root { function: function.name.clone(), symbol: format!("fabric_init_{}", function.name.replace(|c: char| !c.is_ascii_alphanumeric(), "_")), interrupt: None });
            inits.push(function.name.clone());
        }
        if attr(function, "panic_handler").is_some() {
            if panic_handler.is_some() {
                errors.push("E0641: more than one `@panic_handler`".into());
            }
            panic_handler = Some(function.name.clone());
        }
    }
    let mut naked: HashMap<Name, Vec<u8>> = HashMap::new();
    for function in &functions {
        if attr(function, "naked").is_none() {
            continue;
        }
        let sources = literals_before(function, "asm::text");
        let has_symbol = roots.iter().any(|root| root.function == function.name);
        if sources.is_empty() || function.code.iter().filter(|op| matches!(op, Op::CallNative(..))).count() != sources.len() {
            errors.push(format!("E0641: the body of `@naked` function `{}` must be only `asm::text(->source:\"...\")` calls, which are joined line by line", function.name));
        } else if !has_symbol {
            errors.push(format!("E0641: `@naked` function `{}` needs `@entry` or `@export(\"symbol\")` so something can reach it", function.name));
        } else if roots.iter().any(|root| root.function == function.name && root.interrupt.is_some()) {
            errors.push(format!("E0641: `@naked` function `{}` cannot be `@interrupt`; point an IDT gate at its `@export` symbol instead", function.name));
        } else {
            match crate::asm::assemble(&sources.iter().map(|source| &**source).collect::<Vec<_>>().join("\n")) {
                Ok(bytes) => {
                    naked.insert(function.name.clone(), bytes);
                }
                Err(reason) => errors.push(format!("E0641: `{}`: {reason}", function.name)),
            }
        }
    }
    if entry.is_none() && !options.no_entry {
        errors.push("E0641: a freestanding program needs one `@entry` function (or pass --no-entry for a library object)".into());
    }

    let by_name: HashMap<&Name, &Rc<Function>> = functions.iter().map(|function| (&function.name, *function)).collect();
    let mut reachable: Vec<Name> = Vec::new();
    let mut queue: Vec<Name> = roots.iter().map(|root| root.function.clone()).collect();
    queue.extend(panic_handler.clone());
    while let Some(name) = queue.pop() {
        if reachable.contains(&name) {
            continue;
        }
        let Some(function) = by_name.get(&name) else { continue };
        if naked.contains_key(&name) {
            continue;
        }
        reachable.push(name.clone());
        for op in &function.code {
            if let Op::Call(callee, _) = op {
                if naked.contains_key(callee) {
                    errors.push(format!("E0641: `{name}` calls `@naked` function `{callee}`; declare a `@extern(\"symbol\")` function for its exported symbol and call that"));
                }
                queue.push(callee.clone());
            }
        }
    }
    for name in reachable.iter().chain(naked.keys()) {
        let function = by_name[name];
        if attr(function, "unsafe").is_some() {
            continue;
        }
        let mut seen: Vec<&str> = Vec::new();
        for op in &function.code {
            if let Op::CallNative(native, _) = op {
                let used = native.name();
                if (used.starts_with("asm::") || used == "raw::map") && !seen.contains(&used) {
                    seen.push(used);
                }
            }
        }
        if !seen.is_empty() && !naked.contains_key(name) {
            errors.push(format!("E0642: `{name}` uses {} and must be marked `@unsafe`", seen.iter().map(|used| format!("`{used}`")).collect::<Vec<_>>().join(", ")));
        } else if naked.contains_key(name) {
            errors.push(format!("E0642: `@naked` function `{name}` runs raw machine code and must be marked `@unsafe`"));
        }
    }
    for name in &reachable {
        if !sigs.contains_key(name) {
            let reason = rejected.get(name).cloned().unwrap_or_else(|| "it cannot be compiled".into());
            errors.push(format!("E0641: `{name}` cannot be compiled freestanding: {reason}"));
        }
    }
    let check_root = |name: &Name, allow_params: usize, errors: &mut Vec<String>| {
        if let Some(sig) = sigs.get(name) {
            if sig.params.iter().any(|param| !matches!(param, T::Num | T::Bool | T::Block))
                || !matches!(sig.ret, T::Num | T::Bool | T::Block | T::Unit)
            {
                errors.push(format!("E0641: `{name}` is called from outside Fabric, so its parameters and result must be numbers, bools or raw::Block pointers"));
            }
            if sig.params.len() > allow_params {
                errors.push(format!("E0641: `{name}` can take at most {allow_params} parameter(s) here"));
            }
        }
    };
    for root in &roots {
        if naked.contains_key(&root.function) {
            continue;
        }
        let limit = if root.interrupt.is_some() { 3 } else if inits.contains(&root.function) { 0 } else { 6 };
        check_root(&root.function, limit, &mut errors);
    }
    if let Some(name) = &panic_handler {
        check_root(name, 3, &mut errors);
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let mut flags = settings::builder();
    let set = |flags: &mut settings::Builder, key: &str, value: &str| flags.set(key, value).map_err(|error| vec![format!("E0641: {error}")]);
    set(&mut flags, "opt_level", "speed")?;
    set(&mut flags, "is_pic", "false")?;
    set(&mut flags, "unwind_info", "false")?;
    set(&mut flags, "preserve_frame_pointers", "true")?;
    let mut isa_builder = isa::lookup_by_name("x86_64-unknown-none-elf").map_err(|error| vec![format!("E0641: {error}")])?;
    for feature in ["has_sse3", "has_ssse3", "has_sse41", "has_sse42", "has_popcnt"] {
        isa_builder.enable(feature).map_err(|error| vec![format!("E0641: {error}")])?;
    }
    let isa = isa_builder.finish(settings::Flags::new(flags)).map_err(|error| vec![format!("E0641: {error}")])?;
    let mut object_builder = ObjectBuilder::new(isa, "fabric", default_libcall_names()).map_err(|error| vec![format!("E0641: {error}")])?;
    object_builder.per_function_section(true);
    let mut module = ObjectModule::new(object_builder);
    let fail = |error: cranelift_module::ModuleError| vec![format!("E0641: {error}")];

    crate::jit::REPORTS.with(|reports| reports.borrow_mut().clear());
    crate::jit::CAPTURE_IR.with(|flag| flag.set(options.capture_ir));
    let mut helper_ids: Vec<(&'static str, FuncId)> = Vec::new();
    for (name, arity, _) in MATH_HELPERS {
        let mut helper_sig = module.make_signature();
        for _ in 0..arity {
            helper_sig.params.push(AbiParam::new(types::F64));
        }
        helper_sig.returns.push(AbiParam::new(types::F64));
        let id = module.declare_function(&format!("fabric_{name}"), Linkage::Import, &helper_sig).map_err(fail)?;
        helper_ids.push((name, id));
    }
    let mut asm_ids: Vec<(&'static str, FuncId)> = Vec::new();
    for (name, arity, returns) in ASM {
        let mut helper_sig = module.make_signature();
        for _ in 0..*arity {
            helper_sig.params.push(AbiParam::new(types::F64));
        }
        if *returns {
            helper_sig.returns.push(AbiParam::new(types::F64));
        }
        let id = module.declare_function(&format!("fabric_asm_{name}"), Linkage::Import, &helper_sig).map_err(fail)?;
        asm_ids.push((name, id));
    }

    let order: Vec<Name> = functions.iter().map(|function| function.name.clone()).filter(|name| reachable.contains(name)).collect();
    let mut ids: HashMap<Name, FuncId> = HashMap::new();
    for name in &order {
        let sig = &sigs[name];
        if sig.indirect {
            continue;
        }
        let id = match &sig.external {
            Some(symbol) => module.declare_function(symbol, Linkage::Import, &c_signature(&module, sig)).map_err(fail)?,
            None => module.declare_function(&format!("fabric:{name}"), Linkage::Local, &signature(&module, sig)).map_err(fail)?,
        };
        ids.insert(name.clone(), id);
    }

    let mut cell_names: Vec<Name> = Vec::new();
    for name in &order {
        if sigs[name].external.is_some() {
            continue;
        }
        for (global, _) in global_uses(by_name[name]) {
            if !cell_names.contains(&global) {
                cell_names.push(global);
            }
        }
    }
    let gtypes: HashMap<Name, T> = hints.iter().filter_map(|(name, ty)| T::from_ty(Some(*ty)).map(|ty| (name.clone(), ty))).collect();
    let cell_types: Vec<T> = cell_names.iter().map(|name| gtypes.get(name).copied().unwrap_or(T::Num)).collect();
    let cells: Rc<HashMap<Name, (usize, T)>> =
        Rc::new(cell_names.iter().enumerate().map(|(index, name)| (name.clone(), (index, cell_types[index]))).collect());
    let tables: Rc<RefCell<Tables>> = Rc::new(RefCell::new(Tables::default()));
    let sigs = Rc::new(sigs);
    let mut thunks: Vec<(String, Vec<u8>, FuncId)> = Vec::new();
    for name in &order {
        for source in literals_before(by_name[name], "asm::inline") {
            let symbol = crate::jit::inline_symbol(&source);
            if thunks.iter().any(|(known, _, _)| *known == symbol) {
                continue;
            }
            let bytes = inline_thunk(&source).map_err(|reason| vec![format!("E0641: `{name}`: asm::inline: {reason}")])?;
            let signature = module.make_signature();
            let id = module.declare_function(&symbol, Linkage::Local, &signature).map_err(fail)?;
            thunks.push((symbol, bytes, id));
        }
    }
    let mut builder_ctx = FunctionBuilderContext::new();
    for name in &order {
        if sigs[name].external.is_some() {
            continue;
        }
        let findex = functions.iter().position(|function| function.name == *name).unwrap_or(0) as u32;
        define(
            &mut module,
            &mut builder_ctx,
            by_name[name],
            &plans[name],
            &sigs[name],
            &ids,
            &sigs,
            &helper_ids,
            &[],
            &asm_ids,
            &cells,
            &tables,
            findex,
            ids[name],
        )
        .map_err(|reason| vec![format!("E0641: `{name}`: {reason}")])?;
    }

    let reports: Vec<crate::jit::Report> = crate::jit::REPORTS.with(|reports| std::mem::take(&mut *reports.borrow_mut()));
    crate::jit::CAPTURE_IR.with(|flag| flag.set(false));
    if let Some(limit) = options.max_frame {
        let mut too_big: Vec<String> = reports.iter().filter(|report| report.frame > limit).map(|report| format!("E0644: `{}` has a {}-byte stack frame, over the --max-frame limit of {limit}", report.function, report.frame)).collect();
        too_big.sort();
        if !too_big.is_empty() {
            return Err(too_big);
        }
    }
    for (_, bytes, id) in &thunks {
        module.define_function_bytes(*id, 16, bytes, &[]).map_err(fail)?;
    }

    let initial = initial_values(&program.main);
    let mut cell_bytes: Vec<u8> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (name, ty) in cell_names.iter().zip(&cell_types) {
        let value = initial.get(name).copied();
        if value.is_none() {
            notes.push(format!("global `${name}` has no constant initial value at the top of the program; it starts at 0"));
        }
        let bits = match ty {
            T::Bool => value.unwrap_or(0.0).to_bits() as u64 & 1,
            _ => value.unwrap_or(0.0).to_bits(),
        };
        let bits = if *ty == T::Bool { u64::from(value.unwrap_or(0.0) != 0.0) } else { bits };
        cell_bytes.extend_from_slice(&bits.to_le_bytes());
    }
    if cell_bytes.is_empty() {
        cell_bytes.extend_from_slice(&[0; 8]);
    }
    let cells_data = define_data(&mut module, "__fabric_cells", true, DataDescription::new(), Some(cell_bytes), 0).map_err(fail)?;
    let ctx_data = define_data(&mut module, "__fabric_ctx", true, DataDescription::new(), None, std::mem::size_of::<Ctx>()).map_err(fail)?;

    let halt = {
        let mut halt_sig = module.make_signature();
        halt_sig.params.clear();
        module.declare_function("fabric_default_panic", Linkage::Import, &halt_sig).map_err(fail)?
    };
    let panic_target = panic_handler.as_ref().map(|name| (ids[name], sigs[name].params.len()));

    let mut wrappers: Vec<(Root, FuncId)> = Vec::new();
    for root in &roots {
        if let Some(bytes) = naked.get(&root.function) {
            let signature = match module.declarations().get_name(&root.symbol) {
                Some(cranelift_module::FuncOrDataId::Func(known)) => module.declarations().get_function_decl(known).signature.clone(),
                _ => module.make_signature(),
            };
            let id = module.declare_function(&root.symbol, Linkage::Export, &signature).map_err(fail)?;
            module.define_function_bytes(id, 16, bytes, &[]).map_err(fail)?;
            wrappers.push((root.clone(), id));
            continue;
        }
        let sig = &sigs[&root.function];
        let id = module.declare_function(&root.symbol, Linkage::Export, &c_signature(&module, sig)).map_err(fail)?;
        build_wrapper(&mut module, &mut builder_ctx, id, ids[&root.function], sig, ctx_data, cells_data, panic_target, halt, options.max_depth).map_err(|reason| vec![format!("E0641: wrapper for `{}`: {reason}", root.function)])?;
        wrappers.push((root.clone(), id));
    }

    let mut table = DataDescription::new();
    table.define(vec![0u8; 256 * 8].into_boxed_slice());
    for (root, id) in &wrappers {
        if let Some(vector) = root.interrupt {
            let reference = module.declare_func_in_data(*id, &mut table);
            table.write_function_addr((vector * 8) as u32, reference);
        }
    }
    let table_id = module.declare_data("fabric_isr_table", Linkage::Export, true, false).map_err(fail)?;
    module.define_data(table_id, &table).map_err(fail)?;

    if !inits.is_empty() {
        let mut array = DataDescription::new();
        array.define(vec![0u8; inits.len() * 8].into_boxed_slice());
        array.set_custom_section(".init_array");
        array.set_align(8);
        for (position, init) in inits.iter().enumerate() {
            let id = wrappers.iter().find(|(root, _)| root.function == *init).map(|(_, id)| *id).ok_or_else(|| vec![format!("E0641: no wrapper for `@init` function `{init}`")])?;
            let reference = module.declare_func_in_data(id, &mut array);
            array.write_function_addr((position * 8) as u32, reference);
        }
        let array_id = module.declare_data("fabric_init_array", Linkage::Export, true, false).map_err(fail)?;
        module.define_data(array_id, &array).map_err(fail)?;
    }

    let product = module.finish();
    let mut placements: Vec<(String, String)> = Vec::new();
    for function in &functions {
        let Some(section) = attr(function, "section").and_then(|attr| attr.arg.clone()) else { continue };
        let symbol = match wrappers.iter().find(|(root, _)| root.function == function.name) {
            Some((root, _)) => root.symbol.clone(),
            None if ids.contains_key(&function.name) => format!("fabric:{}", function.name),
            None => continue,
        };
        placements.push((section.to_string(), format!(".text.{symbol}")));
    }
    let object = product.emit().map_err(|error| vec![format!("E0641: {error}")])?;
    let object = name_function_sections(object).map_err(|reason| vec![format!("E0641: {reason}")])?;

    let mut map = String::from("# index  function  symbol\n");
    for (index, function) in functions.iter().enumerate() {
        let symbol = wrappers.iter().find(|(root, _)| root.function == function.name).map(|(root, _)| root.symbol.clone()).unwrap_or_else(|| format!("fabric:{}", function.name));
        map.push_str(&format!("{index}\t{}\t{symbol}\n", function.name));
    }
    for note in notes {
        map.push_str(&format!("# note: {note}\n"));
    }
    let mut frames: Vec<(&String, u32)> = reports.iter().map(|report| (&report.function, report.frame)).collect();
    frames.sort();
    for (function, frame) in frames {
        map.push_str(&format!("# frame: {function} {frame} bytes\n"));
    }
    let clif: String = reports.iter().map(|report| format!("; function {}\n{}\n", report.function, report.clif)).collect();
    Ok(Built { object, entry, placements, map, clif })
}

fn define_data(module: &mut ObjectModule, name: &str, writable: bool, mut description: DataDescription, bytes: Option<Vec<u8>>, zero: usize) -> Result<DataId, cranelift_module::ModuleError> {
    match bytes {
        Some(bytes) => description.define(bytes.into_boxed_slice()),
        None => description.define_zeroinit(zero),
    }
    description.set_align(16);
    let id = module.declare_data(name, Linkage::Local, writable, false)?;
    module.define_data(id, &description)?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
fn build_wrapper(
    module: &mut ObjectModule,
    builder_ctx: &mut FunctionBuilderContext,
    id: FuncId,
    internal: FuncId,
    sig: &Sig,
    ctx_data: DataId,
    cells_data: DataId,
    panic_target: Option<(FuncId, usize)>,
    halt: FuncId,
    max_depth: u32,
) -> Result<(), String> {
    let config = module.target_config();
    let mut context = module.make_context();
    context.func.signature = c_signature(module, sig);
    let internal_ref = module.declare_func_in_func(internal, &mut context.func);
    let halt_ref = module.declare_func_in_func(halt, &mut context.func);
    let panic_ref = panic_target.map(|(handler, count)| (module.declare_func_in_func(handler, &mut context.func), count));
    let ctx_global = module.declare_data_in_func(ctx_data, &mut context.func);
    let cells_global = module.declare_data_in_func(cells_data, &mut context.func);
    {
        let mut b = FunctionBuilder::new(&mut context.func, builder_ctx);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let params: Vec<ir::Value> = b.block_params(entry).to_vec();
        let ctx = b.ins().symbol_value(types::I64, ctx_global);
        let flags = MemFlagsData::trusted();
        let saved = b.ins().load(types::I32, flags, ctx, FAULT_OFFSET);
        let zero = b.ins().iconst(types::I32, 0);
        b.ins().store(flags, zero, ctx, FAULT_OFFSET);
        let limit = b.ins().iconst(types::I32, i64::from(max_depth));
        b.ins().store(flags, limit, ctx, LIMIT_OFFSET);
        let cells = b.ins().symbol_value(types::I64, cells_global);
        b.ins().store(flags, cells, ctx, CELLS_OFFSET);
        let mut args = vec![ctx];
        for (index, (kind, value)) in sig.params.iter().zip(params.iter().copied()).enumerate() {
            if matches!(kind, T::Block) {
                let slot = b.create_sized_stack_slot(ir::StackSlotData::new(ir::StackSlotKind::ExplicitSlot, 16, 3));
                let length = b.ins().iconst(types::I64, 1 << 47);
                b.ins().stack_store(types::I64, value, slot, 0);
                b.ins().stack_store(types::I64, length, slot, 8);
                args.push(b.ins().stack_addr(types::I64, slot, 0));
            } else {
                args.push(from_c(&mut b, value, sig.c_param(index)));
            }
        }
        let call = b.ins().call(internal_ref, &args);
        let result = b.inst_results(call)[0];
        let fault = b.ins().load(types::I32, flags, ctx, FAULT_OFFSET);
        let panicked = b.create_block();
        let finished = b.create_block();
        b.ins().brif(fault, panicked, &[], finished, &[]);
        b.switch_to_block(finished);
        b.ins().store(flags, saved, ctx, FAULT_OFFSET);
        match sig.ret {
            T::Block => {
                let pointer = b.ins().load(types::I64, flags, result, 0);
                b.ins().return_(&[pointer]);
            }
            T::Num | T::Bool => {
                let converted = to_c(&mut b, result, sig.ret, sig.c_return());
                b.ins().return_(&[converted]);
            }
            _ => {
                b.ins().return_(&[]);
            }
        }
        b.switch_to_block(panicked);
        match panic_ref {
            Some((handler, count)) => {
                let code = b.ins().fcvt_from_uint(types::F64, fault);
                let function_id = b.ins().load(types::I32, flags, ctx, TRACE_OFFSET);
                let pc = b.ins().load(types::I32, flags, ctx, TRACE_OFFSET + 4);
                let function_id = b.ins().fcvt_from_uint(types::F64, function_id);
                let pc = b.ins().fcvt_from_uint(types::F64, pc);
                b.ins().store(flags, zero, ctx, FAULT_OFFSET);
                b.ins().store(flags, zero, ctx, DEPTH_OFFSET);
                b.ins().store(flags, zero, ctx, TRACE_LEN_OFFSET);
                let all = [code, function_id, pc];
                let mut handler_args = vec![ctx];
                handler_args.extend(all.iter().take(count).copied());
                b.ins().call(handler, &handler_args);
            }
            None => {}
        }
        b.ins().call(halt_ref, &[]);
        b.ins().trap(ir::TrapCode::user(1).unwrap());
        b.seal_all_blocks();
        b.finalize(config);
    }
    module.define_function(id, &mut context).map_err(|error| format!("{error:?}"))?;
    module.clear_context(&mut context);
    Ok(())
}

pub const BOOT_OBJECT: &[u8] = include_bytes!("kernel/boot.o");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    None,
    Multiboot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Linker {
    Auto,
    System,
    Builtin,
}

pub struct LinkOptions {
    pub linker: Linker,
    pub raw_binary: bool,
    pub boot: Boot,
    pub script: Option<std::path::PathBuf>,
    pub base: u64,
    pub extra: Vec<std::path::PathBuf>,
}

fn section_groups(built: &Built, options: &LinkOptions) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    if options.boot == Boot::Multiboot {
        groups.push((".text.boot".into(), vec![".text.boot".into()]));
    }
    for (output, input) in &built.placements {
        match groups.iter_mut().find(|(name, _)| name == output) {
            Some((_, inputs)) => inputs.push(input.clone()),
            None => groups.push((output.clone(), vec![input.clone()])),
        }
    }
    groups
}

pub fn linker_script(built: &Built, options: &LinkOptions) -> String {
    let entry = match options.boot {
        Boot::Multiboot => "fabric_boot".to_string(),
        Boot::None => built.entry.clone().unwrap_or_else(|| "_start".into()),
    };
    let mut script = format!("ENTRY({entry})\nSECTIONS {{\n    . = {:#x};\n", options.base);
    if options.boot == Boot::Multiboot {
        script.push_str("    .multiboot : { KEEP(*(.multiboot)) }\n");
    }
    let groups = section_groups(built, options);
    for (output, inputs) in &groups {
        script.push_str(&format!("    {output} : ALIGN(16) {{\n"));
        for input in inputs {
            script.push_str(&format!("        KEEP(*(\"{input}\"))\n"));
        }
        script.push_str("    }\n");
    }
    script.push_str(
        "    .text : ALIGN(16) { *(.text .text.*) }\n\
    .rodata : ALIGN(16) { *(.rodata .rodata.*) }\n\
    .init_array : ALIGN(8) { __init_array_start = .; KEEP(*(.init_array .init_array.*)) __init_array_end = .; }\n\
    .data : ALIGN(16) { *(.data .data.*) }\n\
    .bss : ALIGN(16) {\n        __bss_start = .;\n        *(.bss .bss.*)\n        *(COMMON)\n        __bss_end = .;\n    }\n\
    _end = .;\n\
    /DISCARD/ : { *(.comment) *(.note .note.*) *(.eh_frame*) }\n}\n",
    );
    script
}

fn tool(env: &str, candidates: &[&str]) -> Option<String> {
    if let Ok(path) = std::env::var(env) {
        return Some(path);
    }
    candidates.iter().find(|name| std::process::Command::new(name).arg("--version").output().is_ok()).map(|name| name.to_string())
}

fn run(command: &mut std::process::Command, what: &str) -> Result<(), String> {
    let output = command.output().map_err(|error| format!("cannot run {what}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed:\n{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    }
}

pub fn link(built: &Built, output: &std::path::Path, options: &LinkOptions) -> Result<String, String> {
    let directory = std::env::temp_dir().join(format!("fabric-link-{}", std::process::id()));
    std::fs::create_dir_all(&directory).map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
    let result = link_in(built, output, options, &directory);
    let _ = std::fs::remove_dir_all(&directory);
    result
}

fn link_in(built: &Built, output: &std::path::Path, options: &LinkOptions, directory: &std::path::Path) -> Result<String, String> {
    let write = |name: &str, bytes: &[u8]| -> Result<std::path::PathBuf, String> {
        let path = directory.join(name);
        std::fs::write(&path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        Ok(path)
    };
    let mut objects = vec![write("program.o", &built.object)?, write("rt.o", RUNTIME_OBJECT)?];
    if options.boot == Boot::Multiboot {
        objects.push(write("boot.o", BOOT_OBJECT)?);
    }
    for (index, extra) in options.extra.iter().enumerate() {
        let extension = extra.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        let target = directory.join(format!("extra{index}.o"));
        match extension {
            "o" => objects.push(extra.clone()),
            "S" | "s" => {
                let cc = tool("FABRIC_CC", &["cc", "gcc", "clang"]).ok_or("assembling .S files needs a C compiler (set FABRIC_CC)")?;
                run(std::process::Command::new(cc).args(["-c", "-x", "assembler-with-cpp", "-o"]).arg(&target).arg(extra), "the assembler")?;
                objects.push(target);
            }
            "asm" | "nasm" => {
                let nasm = tool("FABRIC_NASM", &["nasm"]).ok_or("assembling .asm files needs nasm (set FABRIC_NASM)")?;
                run(std::process::Command::new(nasm).args(["-f", "elf64", "-o"]).arg(&target).arg(extra), "nasm")?;
                objects.push(target);
            }
            other => return Err(format!("don't know how to link `{}` (extension `{other}`); use .o, .S, .s or .asm", extra.display())),
        }
    }
    let system = match options.linker {
        Linker::System => true,
        Linker::Builtin => false,
        Linker::Auto => options.script.is_some(),
    };
    if !system {
        if options.script.is_some() {
            return Err("the built-in linker lays sections out itself; use `--linker system` with `--linker-script`".into());
        }
        let mut inputs = Vec::new();
        for object in &objects {
            let bytes = std::fs::read(object).map_err(|error| format!("cannot read {}: {error}", object.display()))?;
            inputs.push(crate::link::Input { name: object.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(), bytes });
        }
        let entry = match options.boot {
            Boot::Multiboot => Some("fabric_boot".to_string()),
            Boot::None => built.entry.clone(),
        };
        let layout = crate::link::Layout { base: options.base, entry, groups: section_groups(built, options) };
        let image = crate::link::link(&inputs, &layout)?;
        if options.raw_binary {
            std::fs::write(output, image.binary()).map_err(|error| format!("cannot write {}: {error}", output.display()))?;
            return Ok(format!("wrote raw binary {} (loads at {:#x}, entry {:#x})", output.display(), options.base, image.entry));
        }
        if options.boot == Boot::Multiboot {
            std::fs::write(output, image.elf32()?).map_err(|error| format!("cannot write {}: {error}", output.display()))?;
            let debug = output.with_extension("elf64");
            std::fs::write(&debug, image.elf64()).map_err(|error| format!("cannot write {}: {error}", debug.display()))?;
            return Ok(format!("linked {} (Multiboot, ELF32 container) and {} (ELF64, for debugging), built-in linker", output.display(), debug.display()));
        }
        std::fs::write(output, image.elf64()).map_err(|error| format!("cannot write {}: {error}", output.display()))?;
        return Ok(format!("linked {} with the built-in linker", output.display()));
    }
    if options.raw_binary {
        return Err("`--emit bin` needs the built-in linker".into());
    }
    let script_path = match &options.script {
        Some(path) => path.clone(),
        None => write("link.ld", linker_script(built, options).as_bytes())?,
    };
    let linker = tool("FABRIC_LD", &["ld.lld", "ld"]).ok_or("no linker found: install binutils or lld, or set FABRIC_LD")?;
    let linked = if options.boot == Boot::Multiboot { directory.join("kernel.elf64") } else { output.to_path_buf() };
    let mut command = std::process::Command::new(&linker);
    command.args(["-nostdlib", "-static", "-z", "noexecstack", "-z", "max-page-size=4096", "-m", "elf_x86_64", "-T"]).arg(&script_path).arg("-o").arg(&linked);
    for object in &objects {
        command.arg(object);
    }
    run(&mut command, &linker)?;
    let mut note = format!("linked {}", output.display());
    if options.boot == Boot::Multiboot {
        let objcopy = tool("FABRIC_OBJCOPY", &["objcopy", "llvm-objcopy"]).ok_or("--boot multiboot needs objcopy (set FABRIC_OBJCOPY)")?;
        run(std::process::Command::new(objcopy).args(["-O", "elf32-i386"]).arg(&linked).arg(output), "objcopy")?;
        let debug = output.with_extension("elf64");
        std::fs::copy(&linked, &debug).map_err(|error| format!("cannot write {}: {error}", debug.display()))?;
        note = format!("linked {} (Multiboot, ELF32 container) and {} (ELF64, for debugging)", output.display(), debug.display());
    }
    Ok(note)
}


fn name_function_sections(mut bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    fn u16_at(bytes: &[u8], at: usize) -> usize {
        u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize
    }
    fn u32_at(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }
    fn u64_at(bytes: &[u8], at: usize) -> usize {
        u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) as usize
    }
    if bytes.len() < 64 || &bytes[..4] != b"\x7fELF" || bytes[4] != 2 || bytes[5] != 1 {
        return Err("the code generator did not produce a little-endian ELF64 object".into());
    }
    let table = u64_at(&bytes, 0x28);
    let width = u16_at(&bytes, 0x3a);
    let count = u16_at(&bytes, 0x3c);
    let names_index = u16_at(&bytes, 0x3e);
    let header = |index: usize| table + index * width;
    if table == 0 || header(count) > bytes.len() || names_index >= count {
        return Err("malformed object section table".into());
    }
    let names_offset = u64_at(&bytes, header(names_index) + 24);
    let names_size = u64_at(&bytes, header(names_index) + 32);
    let mut names = bytes[names_offset..names_offset + names_size].to_vec();
    let section_name = |names: &[u8], at: usize| -> String {
        let end = names[at..].iter().position(|byte| *byte == 0).map_or(names.len(), |length| at + length);
        String::from_utf8_lossy(&names[at..end]).into_owned()
    };

    let mut renamed: HashMap<usize, String> = HashMap::new();
    for index in 0..count {
        if u32_at(&bytes, header(index) + 4) != 2 {
            continue;
        }
        let symbols = u64_at(&bytes, header(index) + 24);
        let size = u64_at(&bytes, header(index) + 32);
        let strings = header(u32_at(&bytes, header(index) + 40));
        let strings_offset = u64_at(&bytes, strings + 24);
        for symbol in (0..size / 24).map(|entry| symbols + entry * 24) {
            let info = bytes[symbol + 4];
            let section = u16_at(&bytes, symbol + 6);
            if info & 0xf != 2 || section == 0 || section >= count {
                continue;
            }
            if section_name(&names, u32_at(&bytes, header(section))) != ".text.subsection" {
                continue;
            }
            let start = strings_offset + u32_at(&bytes, symbol);
            let end = start + bytes[start..].iter().position(|byte| *byte == 0).unwrap_or(0);
            let symbol_name = String::from_utf8_lossy(&bytes[start..end]).into_owned();
            renamed.entry(section).or_insert(symbol_name);
        }
    }

    let mut offsets: HashMap<usize, u32> = HashMap::new();
    for index in 0..count {
        let current = section_name(&names, u32_at(&bytes, header(index)));
        let new = if let Some(symbol) = renamed.get(&index) {
            Some(format!(".text.{symbol}"))
        } else if u32_at(&bytes, header(index) + 4) == 4 {
            renamed.get(&u32_at(&bytes, header(index) + 44)).map(|symbol| format!(".rela.text.{symbol}"))
        } else {
            None
        };
        if let Some(new) = new.filter(|_| current.ends_with("subsection")) {
            offsets.insert(index, names.len() as u32);
            names.extend_from_slice(new.as_bytes());
            names.push(0);
        }
    }
    if offsets.is_empty() {
        return Ok(bytes);
    }
    while bytes.len() % 8 != 0 {
        bytes.push(0);
    }
    let fresh = bytes.len();
    bytes.extend_from_slice(&names);
    for (index, offset) in offsets {
        bytes[header(index)..header(index) + 4].copy_from_slice(&offset.to_le_bytes());
    }
    bytes[header(names_index) + 24..header(names_index) + 32].copy_from_slice(&(fresh as u64).to_le_bytes());
    bytes[header(names_index) + 32..header(names_index) + 40].copy_from_slice(&(names.len() as u64).to_le_bytes());
    Ok(bytes)
}
