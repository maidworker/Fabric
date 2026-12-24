// custom compiler - trademarked by wudk


use crate::types::{HKind, Ty, VKind};
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Native(pub u16);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Default {
    Num(f64),
    Bool(bool),
    Str(&'static str),
}

impl Default {
    pub fn value(self) -> Value {
        match self {
            Default::Num(n) => Value::Num(n),
            Default::Bool(b) => Value::Bool(b),
            Default::Str(s) => Value::Text(s.into()),
        }
    }
}

pub struct ParamSig {
    pub name: &'static str,
    pub ty: Ty,
    pub default: Option<Default>,
    pub label_only: bool,
    pub owned: bool,
}

const fn req(name: &'static str, ty: Ty) -> ParamSig {
    ParamSig { name, ty, default: None, label_only: false, owned: false }
}

const fn own(name: &'static str, ty: Ty) -> ParamSig {
    ParamSig { name, ty, default: None, label_only: false, owned: true }
}

const fn lab(name: &'static str, ty: Ty) -> ParamSig {
    ParamSig { name, ty, default: None, label_only: true, owned: false }
}

const fn labopt(name: &'static str, ty: Ty, default: Default) -> ParamSig {
    ParamSig { name, ty, default: Some(default), label_only: true, owned: false }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Frame,
    Scheduler,
}

pub struct NativeSig {
    pub name: &'static str,
    pub params: &'static [ParamSig],
    pub ret: Ty,
    pub kind: Kind,
    pub rest: bool,
}

const fn plain(name: &'static str, params: &'static [ParamSig], ret: Ty) -> NativeSig {
    NativeSig { name, params, ret, kind: Kind::Plain, rest: false }
}

const fn on_frame(name: &'static str, params: &'static [ParamSig], ret: Ty) -> NativeSig {
    NativeSig { name, params, ret, kind: Kind::Frame, rest: false }
}

const fn variadic(name: &'static str, params: &'static [ParamSig], ret: Ty) -> NativeSig {
    NativeSig { name, params, ret, kind: Kind::Plain, rest: true }
}

const ALPHA: Default = Default::Num(255.0);

pub const NATIVES: &[NativeSig] = &[
    plain("io::stdout", &[], Ty::Sink),
    plain("fs::open", &[lab("path", Ty::Str), labopt("write", Ty::Bool, Default::Bool(false)), labopt("create", Ty::Bool, Default::Bool(false))], Ty::Dir),
    plain("fs::narrow", &[req("dir", Ty::Dir), lab("path", Ty::Str), labopt("write", Ty::Bool, Default::Bool(false))], Ty::Dir),
    plain("fs::close", &[own("dir", Ty::Dir)], Ty::Nil),
    plain("fs::read", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Str),
    plain("fs::write", &[req("dir", Ty::Dir), req("path", Ty::Str), req("contents", Ty::Str)], Ty::Bool),
    plain("fs::append", &[req("dir", Ty::Dir), req("path", Ty::Str), req("contents", Ty::Str)], Ty::Bool),
    plain("fs::exists", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Bool),
    plain("fs::is_file", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Bool),
    plain("fs::is_dir", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Bool),
    plain("fs::mkdir", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Bool),
    plain("fs::list", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Str),
    plain("fs::delete", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Bool),
    plain("fs::copy", &[req("dir", Ty::Dir), req("from", Ty::Str), req("to", Ty::Str)], Ty::Bool),
    plain("fs::move", &[req("dir", Ty::Dir), req("from", Ty::Str), req("to", Ty::Str)], Ty::Bool),
    plain("eng::poll", &[], Ty::Num),
    plain("eng::next", &[req("window", Ty::Window)], Ty::Bool),
    plain("eng::kind", &[req("window", Ty::Window)], Ty::Str),
    plain("eng::key", &[req("window", Ty::Window)], Ty::Str),
    plain("eng::pressed", &[req("window", Ty::Window)], Ty::Bool),
    plain("eng::x", &[req("window", Ty::Window)], Ty::Num),
    plain("eng::y", &[req("window", Ty::Window)], Ty::Num),
    plain("eng::running", &[], Ty::Bool),
    plain("eng::stop", &[], Ty::Nil),
    plain("eng::frames", &[], Ty::Num),
    plain(
        "eng::post",
        &[
            req("window", Ty::Window),
            lab("kind", Ty::Str),
            labopt("key", Ty::Str, Default::Str("")),
            labopt("pressed", Ty::Bool, Default::Bool(true)),
            labopt("x", Ty::Num, Default::Num(0.0)),
            labopt("y", Ty::Num, Default::Num(0.0)),
        ],
        Ty::Nil,
    ),
    plain(
        "ink::open",
        &[
            lab("title", Ty::Str),
            labopt("width", Ty::Num, Default::Num(800.0)),
            labopt("height", Ty::Num, Default::Num(600.0)),
            labopt("resizable", Ty::Bool, Default::Bool(true)),
        ],
        Ty::Window,
    ),
    plain("ink::frame", &[req("window", Ty::Window)], Ty::Frame),
    plain("ink::present", &[req("window", Ty::Window), req("frame", Ty::Frame)], Ty::Nil),
    plain("ink::redraw", &[req("window", Ty::Window)], Ty::Nil),
    plain("ink::resize", &[req("window", Ty::Window), lab("width", Ty::Num), lab("height", Ty::Num)], Ty::Nil),
    plain("ink::set_title", &[req("window", Ty::Window), lab("title", Ty::Str)], Ty::Nil),
    plain("ink::title", &[req("window", Ty::Window)], Ty::Str),
    plain("ink::width", &[req("window", Ty::Window)], Ty::Num),
    plain("ink::height", &[req("window", Ty::Window)], Ty::Num),
    plain("ink::resizable", &[req("window", Ty::Window)], Ty::Bool),
    plain("ink::frames", &[req("window", Ty::Window)], Ty::Num),
    plain("ink::close", &[own("window", Ty::Window)], Ty::Nil),
    on_frame("brew::clear", &[lab("color", Ty::Num), labopt("alpha", Ty::Num, ALPHA)], Ty::Nil),
    on_frame(
        "brew::pixel",
        &[lab("x", Ty::Num), lab("y", Ty::Num), lab("color", Ty::Num), labopt("alpha", Ty::Num, ALPHA)],
        Ty::Nil,
    ),
    on_frame(
        "brew::draw",
        &[
            lab("x", Ty::Num),
            lab("y", Ty::Num),
            lab("width", Ty::Num),
            lab("height", Ty::Num),
            lab("color", Ty::Num),
            labopt("alpha", Ty::Num, ALPHA),
        ],
        Ty::Nil,
    ),
    on_frame(
        "brew::line",
        &[
            lab("x1", Ty::Num),
            lab("y1", Ty::Num),
            lab("x2", Ty::Num),
            lab("y2", Ty::Num),
            lab("color", Ty::Num),
            labopt("alpha", Ty::Num, ALPHA),
        ],
        Ty::Nil,
    ),
    plain(
        "brew::texture",
        &[
            lab("block", Ty::Handle(HKind::Block)),
            lab("width", Ty::Num),
            lab("height", Ty::Num),
            labopt("offset", Ty::Num, Default::Num(0.0)),
        ],
        Ty::Handle(HKind::Texture),
    ),
    plain("brew::texture_free", &[own("texture", Ty::Handle(HKind::Texture))], Ty::Nil),
    plain("brew::texture_width", &[req("texture", Ty::Handle(HKind::Texture))], Ty::Num),
    plain("brew::texture_height", &[req("texture", Ty::Handle(HKind::Texture))], Ty::Num),
    on_frame(
        "brew::stamp",
        &[
            req("texture", Ty::Handle(HKind::Texture)),
            lab("src_x", Ty::Num),
            lab("src_y", Ty::Num),
            lab("src_w", Ty::Num),
            lab("src_h", Ty::Num),
            lab("dst_x", Ty::Num),
            lab("dst_y", Ty::Num),
            lab("dst_w", Ty::Num),
            lab("dst_h", Ty::Num),
            labopt("color", Ty::Num, Default::Num(16777215.0)),
            labopt("alpha", Ty::Num, ALPHA),
        ],
        Ty::Nil,
    ),
    on_frame("brew::sample", &[lab("x", Ty::Num), lab("y", Ty::Num)], Ty::Num),
    NativeSig {
        name: "react::tick",
        params: &[labopt("dt", Ty::Num, Default::Num(16.0)), labopt("continuous", Ty::Bool, Default::Bool(true))],
        ret: Ty::Bool,
        kind: Kind::Scheduler,
        rest: false,
    },
    plain("react::due", &[req("window", Ty::Window)], Ty::Bool),
    plain("bridge::open", &[lab("path", Ty::Str)], Ty::Lib),
    variadic("bridge::call", &[req("lib", Ty::Lib), req("signature", Ty::Str)], Ty::Any),
    plain("bridge::close", &[own("lib", Ty::Lib)], Ty::Nil),
    plain("raw::alloc", &[lab("bytes", Ty::Num), labopt("align", Ty::Num, Default::Num(8.0)), labopt("zeroed", Ty::Bool, Default::Bool(true))], Ty::Handle(HKind::Block)),
    plain("raw::free", &[own("block", Ty::Handle(HKind::Block))], Ty::Nil),
    plain("raw::size", &[lab("block", Ty::Handle(HKind::Block))], Ty::Num),
    plain("raw::address", &[lab("block", Ty::Handle(HKind::Block))], Ty::Num),
    plain("raw::fill", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("raw::blend32", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("count", Ty::Num), lab("color", Ty::Num), lab("alpha", Ty::Num)], Ty::Nil),
    plain("raw::mask32", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("mask", Ty::Handle(HKind::Block)), lab("mask_offset", Ty::Num), lab("count", Ty::Num), lab("color", Ty::Num)], Ty::Nil),
    plain("raw::copy", &[lab("from", Ty::Handle(HKind::Block)), lab("from_offset", Ty::Num), lab("to", Ty::Handle(HKind::Block)), lab("to_offset", Ty::Num), lab("length", Ty::Num)], Ty::Nil),
    plain("raw::load", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), labopt("endian", Ty::Str, Default::Str("little"))], Ty::Num),
    plain("raw::store", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("endian", Ty::Str, Default::Str("little"))], Ty::Nil),
    plain("asm::cli", &[], Ty::Nil),
    plain("asm::sti", &[], Ty::Nil),
    plain("asm::int3", &[], Ty::Nil),
    plain("asm::hlt", &[], Ty::Nil),
    plain("asm::pause", &[], Ty::Nil),
    plain("asm::fence", &[], Ty::Nil),
    plain("asm::inb", &[lab("port", Ty::Num)], Ty::Num),
    plain("asm::inw", &[lab("port", Ty::Num)], Ty::Num),
    plain("asm::inl", &[lab("port", Ty::Num)], Ty::Num),
    plain("asm::outb", &[lab("port", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("asm::outw", &[lab("port", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("asm::outl", &[lab("port", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("asm::read_cr0", &[], Ty::Num),
    plain("asm::read_cr2", &[], Ty::Num),
    plain("asm::read_cr3", &[], Ty::Num),
    plain("asm::read_cr4", &[], Ty::Num),
    plain("asm::write_cr0", &[lab("value", Ty::Num)], Ty::Nil),
    plain("asm::write_cr3", &[lab("value", Ty::Num)], Ty::Nil),
    plain("asm::write_cr4", &[lab("value", Ty::Num)], Ty::Nil),
    plain("asm::invlpg", &[lab("address", Ty::Num)], Ty::Nil),
    plain("asm::lgdt", &[lab("address", Ty::Num)], Ty::Nil),
    plain("asm::lidt", &[lab("address", Ty::Num)], Ty::Nil),
    plain("asm::ltr", &[lab("selector", Ty::Num)], Ty::Nil),
    plain("asm::rdmsr", &[lab("msr", Ty::Num)], Ty::Num),
    plain("asm::wrmsr", &[lab("msr", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("asm::rdtsc", &[], Ty::Num),
    plain("asm::set_segments", &[lab("code", Ty::Num), lab("data", Ty::Num)], Ty::Nil),
    plain("asm::isr_stub", &[lab("vector", Ty::Num)], Ty::Num),
    plain("asm::boot_info", &[], Ty::Num),
    plain("asm::inline", &[lab("source", Ty::Str)], Ty::Nil),
    plain("asm::text", &[lab("source", Ty::Str)], Ty::Nil),
    plain("asm::sfence", &[], Ty::Nil),
    plain("asm::lfence", &[], Ty::Nil),
    plain("asm::read_rsp", &[], Ty::Num),
    plain("asm::read_rflags", &[], Ty::Num),
    plain("asm::read_fs_base", &[], Ty::Num),
    plain("asm::read_gs_base", &[], Ty::Num),
    plain("asm::swapgs", &[], Ty::Nil),
    plain("asm::cpuid_eax", &[lab("leaf", Ty::Num), lab("subleaf", Ty::Num)], Ty::Num),
    plain("asm::cpuid_ebx", &[lab("leaf", Ty::Num), lab("subleaf", Ty::Num)], Ty::Num),
    plain("asm::cpuid_ecx", &[lab("leaf", Ty::Num), lab("subleaf", Ty::Num)], Ty::Num),
    plain("asm::cpuid_edx", &[lab("leaf", Ty::Num), lab("subleaf", Ty::Num)], Ty::Num),
    plain("asm::write_fs_base", &[lab("value", Ty::Num)], Ty::Nil),
    plain("asm::write_gs_base", &[lab("value", Ty::Num)], Ty::Nil),
    plain("raw::volatile_load", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), labopt("endian", Ty::Str, Default::Str("little"))], Ty::Num),
    plain("raw::volatile_store", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("endian", Ty::Str, Default::Str("little"))], Ty::Nil),
    plain("raw::atomic_load", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_store", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Nil),
    plain("raw::atomic_add", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_sub", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_and", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_or", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_xor", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_exchange", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::atomic_cas", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("type", Ty::Str), lab("expected", Ty::Num), lab("desired", Ty::Num), labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Num),
    plain("raw::fence", &[labopt("order", Ty::Str, Default::Str("seq_cst"))], Ty::Nil),
    plain("raw::compiler_fence", &[], Ty::Nil),
    plain("raw::static", &[lab("text", Ty::Str)], Ty::Handle(HKind::Block)),
    plain("raw::map", &[lab("address", Ty::Num), lab("length", Ty::Num)], Ty::Handle(HKind::Block)),
    plain("raw::load_text", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Str),
    plain("raw::store_text", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("text", Ty::Str)], Ty::Num),
    plain("raw::arena", &[lab("bytes", Ty::Num), labopt("align", Ty::Num, Default::Num(16.0))], Ty::Handle(HKind::Arena)),
    plain("raw::arena_alloc", &[lab("arena", Ty::Handle(HKind::Arena)), lab("bytes", Ty::Num), labopt("align", Ty::Num, Default::Num(8.0))], Ty::Handle(HKind::Block)),
    plain("raw::arena_used", &[lab("arena", Ty::Handle(HKind::Arena))], Ty::Num),
    plain("raw::arena_reset", &[lab("arena", Ty::Handle(HKind::Arena))], Ty::Nil),
    plain("raw::arena_free", &[own("arena", Ty::Handle(HKind::Arena))], Ty::Nil),
    plain("raw::bit_and", &[lab("a", Ty::Num), lab("b", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::bit_or", &[lab("a", Ty::Num), lab("b", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::bit_xor", &[lab("a", Ty::Num), lab("b", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::bit_not", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::shift_left", &[lab("value", Ty::Num), lab("bits", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::shift_right", &[lab("value", Ty::Num), lab("bits", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0)), labopt("arithmetic", Ty::Bool, Default::Bool(false))], Ty::Num),
    plain("raw::rotate_left", &[lab("value", Ty::Num), lab("bits", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::rotate_right", &[lab("value", Ty::Num), lab("bits", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::popcount", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::leading_zeros", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::trailing_zeros", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::byte_swap", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("raw::wrap", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(32.0)), labopt("signed", Ty::Bool, Default::Bool(false))], Ty::Num),
    plain("raw::bit_get", &[lab("value", Ty::Num), lab("bit", Ty::Num)], Ty::Bool),
    plain("raw::bit_set", &[lab("value", Ty::Num), lab("bit", Ty::Num), labopt("on", Ty::Bool, Default::Bool(true)), labopt("width", Ty::Num, Default::Num(32.0))], Ty::Num),
    plain("host::arg_count", &[], Ty::Num),
    plain("host::arg", &[lab("index", Ty::Num)], Ty::Any),
    plain("host::env", &[lab("name", Ty::Str)], Ty::Any),
    plain("host::env_set", &[lab("name", Ty::Str), lab("value", Ty::Str)], Ty::Nil),
    plain("host::env_remove", &[lab("name", Ty::Str)], Ty::Nil),
    plain("host::env_names", &[], Ty::Str),
    plain("host::exit", &[labopt("code", Ty::Num, Default::Num(0.0))], Ty::Nil),
    plain("host::fail", &[lab("message", Ty::Str)], Ty::Nil),
    plain("host::os", &[], Ty::Str),
    plain("host::arch", &[], Ty::Str),
    plain("host::family", &[], Ty::Str),
    plain("host::pointer_width", &[], Ty::Num),
    plain("host::endian", &[], Ty::Str),
    plain("host::cpu_count", &[], Ty::Num),
    plain("host::pid", &[], Ty::Num),
    plain("host::cwd", &[], Ty::Str),
    plain("host::program", &[], Ty::Str),
    plain("console::read_line", &[], Ty::Any),
    plain("console::read_all", &[], Ty::Str),
    plain("console::write", &[lab("text", Ty::Str), labopt("stream", Ty::Str, Default::Str("stdout"))], Ty::Nil),
    plain("console::is_terminal", &[labopt("stream", Ty::Str, Default::Str("stdout"))], Ty::Bool),
    plain("clock::monotonic_ns", &[], Ty::Num),
    plain("clock::wall_ms", &[], Ty::Num),
    plain("clock::sleep", &[lab("milliseconds", Ty::Num)], Ty::Nil),
    plain("clock::elapsed_ms", &[lab("since_ns", Ty::Num)], Ty::Num),
    plain("clock::delta_seconds", &[lab("previous_ns", Ty::Num)], Ty::Num),
    plain("clock::deadline", &[lab("milliseconds", Ty::Num)], Ty::Num),
    plain("clock::expired", &[lab("deadline_ns", Ty::Num)], Ty::Bool),
    plain("calc::pi", &[], Ty::Num),
    plain("calc::tau", &[], Ty::Num),
    plain("calc::e", &[], Ty::Num),
    plain("calc::infinity", &[], Ty::Num),
    plain("calc::nan", &[], Ty::Num),
    plain("calc::sin", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::cos", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::tan", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::asin", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::acos", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::atan", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::atan2", &[lab("y", Ty::Num), lab("x", Ty::Num)], Ty::Num),
    plain("calc::sinh", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::cosh", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::tanh", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::sqrt", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::cbrt", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::pow", &[lab("base", Ty::Num), lab("exponent", Ty::Num)], Ty::Num),
    plain("calc::exp", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::ln", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::log", &[lab("value", Ty::Num), lab("base", Ty::Num)], Ty::Num),
    plain("calc::log2", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::log10", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::floor", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::ceil", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::round", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::trunc", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::fract", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::abs", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::sign", &[lab("value", Ty::Num)], Ty::Num),
    plain("calc::min", &[lab("a", Ty::Num), lab("b", Ty::Num)], Ty::Num),
    plain("calc::max", &[lab("a", Ty::Num), lab("b", Ty::Num)], Ty::Num),
    plain("calc::clamp", &[lab("value", Ty::Num), lab("low", Ty::Num), lab("high", Ty::Num)], Ty::Num),
    plain("calc::lerp", &[lab("from", Ty::Num), lab("to", Ty::Num), lab("t", Ty::Num)], Ty::Num),
    plain("calc::inverse_lerp", &[lab("from", Ty::Num), lab("to", Ty::Num), lab("value", Ty::Num)], Ty::Num),
    plain("calc::smoothstep", &[lab("edge0", Ty::Num), lab("edge1", Ty::Num), lab("value", Ty::Num)], Ty::Num),
    plain("calc::hypot", &[lab("x", Ty::Num), lab("y", Ty::Num)], Ty::Num),
    plain("calc::radians", &[lab("degrees", Ty::Num)], Ty::Num),
    plain("calc::degrees", &[lab("radians", Ty::Num)], Ty::Num),
    plain("calc::is_nan", &[lab("value", Ty::Num)], Ty::Bool),
    plain("calc::rng", &[lab("seed", Ty::Num)], Ty::Handle(HKind::Rng)),
    plain("calc::rng_float", &[lab("rng", Ty::Handle(HKind::Rng))], Ty::Num),
    plain("calc::rng_int", &[lab("rng", Ty::Handle(HKind::Rng)), lab("low", Ty::Num), lab("high", Ty::Num)], Ty::Num),
    plain("calc::rng_bool", &[lab("rng", Ty::Handle(HKind::Rng)), labopt("chance", Ty::Num, Default::Num(0.5))], Ty::Bool),
    plain("calc::rng_free", &[own("rng", Ty::Handle(HKind::Rng))], Ty::Nil),
    plain("path::join", &[lab("left", Ty::Str), lab("right", Ty::Str)], Ty::Str),
    plain("path::parent", &[lab("path", Ty::Str)], Ty::Str),
    plain("path::file_name", &[lab("path", Ty::Str)], Ty::Str),
    plain("path::stem", &[lab("path", Ty::Str)], Ty::Str),
    plain("path::extension", &[lab("path", Ty::Str)], Ty::Str),
    plain("path::with_extension", &[lab("path", Ty::Str), lab("extension", Ty::Str)], Ty::Str),
    plain("path::normalize", &[lab("path", Ty::Str)], Ty::Str),
    plain("path::is_absolute", &[lab("path", Ty::Str)], Ty::Bool),
    plain("path::components", &[lab("path", Ty::Str)], Ty::Str),
    plain("str::length_bytes", &[lab("text", Ty::Str)], Ty::Num),
    plain("str::length_chars", &[lab("text", Ty::Str)], Ty::Num),
    plain("str::slice", &[lab("text", Ty::Str), lab("start", Ty::Num), lab("stop", Ty::Num)], Ty::Str),
    plain("str::find", &[lab("text", Ty::Str), lab("needle", Ty::Str), labopt("from", Ty::Num, Default::Num(0.0))], Ty::Num),
    plain("str::contains", &[lab("text", Ty::Str), lab("needle", Ty::Str)], Ty::Bool),
    plain("str::starts_with", &[lab("text", Ty::Str), lab("prefix", Ty::Str)], Ty::Bool),
    plain("str::ends_with", &[lab("text", Ty::Str), lab("suffix", Ty::Str)], Ty::Bool),
    plain("str::replace", &[lab("text", Ty::Str), lab("from", Ty::Str), lab("to", Ty::Str)], Ty::Str),
    plain("str::upper", &[lab("text", Ty::Str)], Ty::Str),
    plain("str::lower", &[lab("text", Ty::Str)], Ty::Str),
    plain("str::trim", &[lab("text", Ty::Str)], Ty::Str),
    plain("str::trim_start", &[lab("text", Ty::Str)], Ty::Str),
    plain("str::trim_end", &[lab("text", Ty::Str)], Ty::Str),
    plain("str::repeat", &[lab("text", Ty::Str), lab("count", Ty::Num)], Ty::Str),
    plain("str::reverse", &[lab("text", Ty::Str)], Ty::Str),
    plain("str::char_at", &[lab("text", Ty::Str), lab("index", Ty::Num)], Ty::Str),
    plain("str::byte_at", &[lab("text", Ty::Str), lab("index", Ty::Num)], Ty::Num),
    plain("str::point", &[lab("text", Ty::Str), lab("offset", Ty::Num)], Ty::Num),
    plain("str::point_width", &[lab("text", Ty::Str), lab("offset", Ty::Num)], Ty::Num),
    plain("str::codepoint", &[lab("text", Ty::Str), lab("index", Ty::Num)], Ty::Num),
    plain("str::from_codepoint", &[lab("codepoint", Ty::Num)], Ty::Str),
    plain("str::compare", &[lab("a", Ty::Str), lab("b", Ty::Str)], Ty::Num),
    plain("str::from_number", &[lab("value", Ty::Num), labopt("decimals", Ty::Num, Default::Num(-1.0))], Ty::Str),
    plain("str::to_number", &[lab("text", Ty::Str)], Ty::Any),
    plain("str::hex", &[lab("value", Ty::Num), labopt("width", Ty::Num, Default::Num(0.0))], Ty::Str),
    plain("str::split", &[lab("text", Ty::Str), lab("separator", Ty::Str)], Ty::Handle(HKind::List)),
    plain("str::join", &[lab("list", Ty::Handle(HKind::List)), lab("separator", Ty::Str)], Ty::Str),
    variadic("str::format", &[req("template", Ty::Str)], Ty::Str),
    plain("json::valid", &[lab("text", Ty::Str)], Ty::Bool),
    plain("json::has", &[lab("text", Ty::Str), lab("path", Ty::Str)], Ty::Bool),
    plain("json::get", &[lab("text", Ty::Str), labopt("path", Ty::Str, Default::Str(""))], Ty::Any),
    plain("json::length", &[lab("text", Ty::Str), labopt("path", Ty::Str, Default::Str(""))], Ty::Num),
    plain("json::keys", &[lab("text", Ty::Str), labopt("path", Ty::Str, Default::Str(""))], Ty::Str),
    plain("json::quote", &[lab("text", Ty::Str)], Ty::Str),
    plain("json::minify", &[lab("text", Ty::Str)], Ty::Str),
    plain("json::pretty", &[lab("text", Ty::Str), labopt("indent", Ty::Num, Default::Num(2.0))], Ty::Str),
    plain("list::new", &[], Ty::Handle(HKind::List)),
    plain("list::free", &[own("list", Ty::Handle(HKind::List))], Ty::Nil),
    plain("list::length", &[lab("list", Ty::Handle(HKind::List))], Ty::Num),
    plain("list::push", &[lab("list", Ty::Handle(HKind::List)), lab("value", Ty::Any)], Ty::Nil),
    plain("list::pop", &[lab("list", Ty::Handle(HKind::List))], Ty::Any),
    plain("list::get", &[lab("list", Ty::Handle(HKind::List)), lab("index", Ty::Num)], Ty::Any),
    plain("list::set", &[lab("list", Ty::Handle(HKind::List)), lab("index", Ty::Num), lab("value", Ty::Any)], Ty::Nil),
    plain("list::insert", &[lab("list", Ty::Handle(HKind::List)), lab("index", Ty::Num), lab("value", Ty::Any)], Ty::Nil),
    plain("list::remove", &[lab("list", Ty::Handle(HKind::List)), lab("index", Ty::Num)], Ty::Any),
    plain("list::clear", &[lab("list", Ty::Handle(HKind::List))], Ty::Nil),
    plain("list::contains", &[lab("list", Ty::Handle(HKind::List)), lab("value", Ty::Any)], Ty::Bool),
    plain("list::index_of", &[lab("list", Ty::Handle(HKind::List)), lab("value", Ty::Any)], Ty::Num),
    plain("list::reverse", &[lab("list", Ty::Handle(HKind::List))], Ty::Nil),
    plain("list::sort", &[lab("list", Ty::Handle(HKind::List))], Ty::Nil),
    plain("list::slice", &[lab("list", Ty::Handle(HKind::List)), lab("start", Ty::Num), lab("stop", Ty::Num)], Ty::Handle(HKind::List)),
    plain("list::extend", &[lab("list", Ty::Handle(HKind::List)), lab("other", Ty::Handle(HKind::List))], Ty::Nil),
    plain("map::new", &[], Ty::Handle(HKind::Map)),
    plain("map::free", &[own("map", Ty::Handle(HKind::Map))], Ty::Nil),
    plain("map::length", &[lab("map", Ty::Handle(HKind::Map))], Ty::Num),
    plain("map::set", &[lab("map", Ty::Handle(HKind::Map)), lab("key", Ty::Str), lab("value", Ty::Any)], Ty::Nil),
    plain("map::get", &[lab("map", Ty::Handle(HKind::Map)), lab("key", Ty::Str)], Ty::Any),
    plain("map::has", &[lab("map", Ty::Handle(HKind::Map)), lab("key", Ty::Str)], Ty::Bool),
    plain("map::remove", &[lab("map", Ty::Handle(HKind::Map)), lab("key", Ty::Str)], Ty::Any),
    plain("map::keys", &[lab("map", Ty::Handle(HKind::Map))], Ty::Handle(HKind::List)),
    plain("map::clear", &[lab("map", Ty::Handle(HKind::Map))], Ty::Nil),
    plain("set::new", &[], Ty::Handle(HKind::Set)),
    plain("set::free", &[own("set", Ty::Handle(HKind::Set))], Ty::Nil),
    plain("set::length", &[lab("set", Ty::Handle(HKind::Set))], Ty::Num),
    plain("set::add", &[lab("set", Ty::Handle(HKind::Set)), lab("value", Ty::Any)], Ty::Bool),
    plain("set::has", &[lab("set", Ty::Handle(HKind::Set)), lab("value", Ty::Any)], Ty::Bool),
    plain("set::remove", &[lab("set", Ty::Handle(HKind::Set)), lab("value", Ty::Any)], Ty::Bool),
    plain("set::values", &[lab("set", Ty::Handle(HKind::Set))], Ty::Handle(HKind::List)),
    plain("set::clear", &[lab("set", Ty::Handle(HKind::Set))], Ty::Nil),
    plain("queue::new", &[], Ty::Handle(HKind::Queue)),
    plain("queue::free", &[own("queue", Ty::Handle(HKind::Queue))], Ty::Nil),
    plain("queue::length", &[lab("queue", Ty::Handle(HKind::Queue))], Ty::Num),
    plain("queue::push_back", &[lab("queue", Ty::Handle(HKind::Queue)), lab("value", Ty::Any)], Ty::Nil),
    plain("queue::push_front", &[lab("queue", Ty::Handle(HKind::Queue)), lab("value", Ty::Any)], Ty::Nil),
    plain("queue::pop_front", &[lab("queue", Ty::Handle(HKind::Queue))], Ty::Any),
    plain("queue::pop_back", &[lab("queue", Ty::Handle(HKind::Queue))], Ty::Any),
    plain("queue::peek_front", &[lab("queue", Ty::Handle(HKind::Queue))], Ty::Any),
    plain("queue::peek_back", &[lab("queue", Ty::Handle(HKind::Queue))], Ty::Any),
    plain("queue::clear", &[lab("queue", Ty::Handle(HKind::Queue))], Ty::Nil),
    plain("fs::walk", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Str),
    plain("fs::size", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Num),
    plain("fs::modified", &[req("dir", Ty::Dir), req("path", Ty::Str)], Ty::Num),
    plain("fs::open_stream", &[req("dir", Ty::Dir), req("path", Ty::Str), labopt("mode", Ty::Str, Default::Str("read"))], Ty::Handle(HKind::Stream)),
    plain("stream::read_line", &[lab("stream", Ty::Handle(HKind::Stream))], Ty::Any),
    plain("stream::read_text", &[lab("stream", Ty::Handle(HKind::Stream)), lab("max_bytes", Ty::Num)], Ty::Str),
    plain("stream::read_block", &[lab("stream", Ty::Handle(HKind::Stream)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Num),
    plain("stream::write_text", &[lab("stream", Ty::Handle(HKind::Stream)), lab("text", Ty::Str)], Ty::Num),
    plain("stream::write_block", &[lab("stream", Ty::Handle(HKind::Stream)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Num),
    plain("stream::flush", &[lab("stream", Ty::Handle(HKind::Stream))], Ty::Nil),
    plain("stream::seek", &[lab("stream", Ty::Handle(HKind::Stream)), lab("position", Ty::Num), labopt("from", Ty::Str, Default::Str("start"))], Ty::Num),
    plain("stream::position", &[lab("stream", Ty::Handle(HKind::Stream))], Ty::Num),
    plain("stream::close", &[own("stream", Ty::Handle(HKind::Stream))], Ty::Nil),
    plain("wire::resolve", &[lab("host", Ty::Str)], Ty::Str),
    plain("wire::resolve_all", &[lab("host", Ty::Str)], Ty::Str),
    plain("wire::tcp_connect", &[lab("host", Ty::Str), lab("port", Ty::Num), labopt("timeout_ms", Ty::Num, Default::Num(5000.0))], Ty::Handle(HKind::Socket)),
    plain("wire::tcp_listen", &[lab("host", Ty::Str), lab("port", Ty::Num)], Ty::Handle(HKind::Socket)),
    plain("wire::udp_bind", &[lab("host", Ty::Str), lab("port", Ty::Num)], Ty::Handle(HKind::Socket)),
    plain("wire::local_port", &[lab("socket", Ty::Handle(HKind::Socket))], Ty::Num),
    plain("wire::wait_readable", &[lab("socket", Ty::Handle(HKind::Socket)), labopt("timeout_ms", Ty::Num, Default::Num(-1.0))], Ty::Bool),
    plain("wire::accept", &[lab("listener", Ty::Handle(HKind::Socket)), labopt("timeout_ms", Ty::Num, Default::Num(-1.0))], Ty::Handle(HKind::Socket)),
    plain("wire::send", &[lab("socket", Ty::Handle(HKind::Socket)), lab("text", Ty::Str)], Ty::Num),
    plain("wire::send_block", &[lab("socket", Ty::Handle(HKind::Socket)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Num),
    plain("wire::recv", &[lab("socket", Ty::Handle(HKind::Socket)), lab("max_bytes", Ty::Num), labopt("timeout_ms", Ty::Num, Default::Num(-1.0))], Ty::Str),
    plain("wire::recv_block", &[lab("socket", Ty::Handle(HKind::Socket)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num), labopt("timeout_ms", Ty::Num, Default::Num(-1.0))], Ty::Num),
    plain("wire::udp_send_to", &[lab("socket", Ty::Handle(HKind::Socket)), lab("host", Ty::Str), lab("port", Ty::Num), lab("text", Ty::Str)], Ty::Num),
    plain("wire::udp_recv", &[lab("socket", Ty::Handle(HKind::Socket)), lab("max_bytes", Ty::Num), labopt("timeout_ms", Ty::Num, Default::Num(-1.0))], Ty::Str),
    plain("wire::last_sender", &[lab("socket", Ty::Handle(HKind::Socket))], Ty::Str),
    plain("wire::close", &[own("socket", Ty::Handle(HKind::Socket))], Ty::Nil),
    variadic("strand::spawn", &[req("function", Ty::Str)], Ty::Handle(HKind::Thread)),
    plain("strand::join", &[own("thread", Ty::Handle(HKind::Thread))], Ty::Any),
    plain("strand::is_finished", &[lab("thread", Ty::Handle(HKind::Thread))], Ty::Bool),
    plain("strand::current_id", &[], Ty::Num),
    plain("strand::yield_now", &[], Ty::Nil),
    plain("strand::mutex_new", &[lab("initial", Ty::Any)], Ty::Handle(HKind::Mutex)),
    plain("strand::lock", &[lab("mutex", Ty::Handle(HKind::Mutex))], Ty::Nil),
    plain("strand::try_lock", &[lab("mutex", Ty::Handle(HKind::Mutex))], Ty::Bool),
    plain("strand::unlock", &[lab("mutex", Ty::Handle(HKind::Mutex))], Ty::Nil),
    plain("strand::mutex_get", &[lab("mutex", Ty::Handle(HKind::Mutex))], Ty::Any),
    plain("strand::mutex_set", &[lab("mutex", Ty::Handle(HKind::Mutex)), lab("value", Ty::Any)], Ty::Nil),
    plain("strand::atomic_new", &[labopt("initial", Ty::Num, Default::Num(0.0))], Ty::Handle(HKind::Atomic)),
    plain("strand::atomic_load", &[lab("atomic", Ty::Handle(HKind::Atomic)), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_store", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Nil),
    plain("strand::atomic_add", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("delta", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_sub", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("delta", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_and", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("mask", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_or", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("mask", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_xor", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("mask", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_swap", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("value", Ty::Num), labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Num),
    plain("strand::atomic_compare_swap", &[lab("atomic", Ty::Handle(HKind::Atomic)), lab("expected", Ty::Num), lab("desired", Ty::Num), labopt("success_order", Ty::Str, Default::Str("seqcst")), labopt("failure_order", Ty::Str, Default::Str("seqcst"))], Ty::Bool),
    plain("strand::atomic_fence", &[labopt("order", Ty::Str, Default::Str("seqcst"))], Ty::Nil),
    plain("strand::channel", &[labopt("capacity", Ty::Num, Default::Num(0.0))], Ty::Handle(HKind::Chan)),
    plain("strand::send", &[lab("channel", Ty::Handle(HKind::Chan)), lab("value", Ty::Any)], Ty::Bool),
    plain("strand::recv", &[lab("channel", Ty::Handle(HKind::Chan)), labopt("timeout_ms", Ty::Num, Default::Num(-1.0))], Ty::Any),
    plain("strand::close", &[lab("channel", Ty::Handle(HKind::Chan))], Ty::Nil),
    plain("strand::pending", &[lab("channel", Ty::Handle(HKind::Chan))], Ty::Num),
    plain("strand::is_closed", &[lab("channel", Ty::Handle(HKind::Chan))], Ty::Bool),
    plain("simd::f32x4", &[lab("x", Ty::Num), lab("y", Ty::Num), lab("z", Ty::Num), lab("w", Ty::Num)], Ty::Vec(VKind::F32x4)),
    plain("simd::i32x4", &[lab("x", Ty::Num), lab("y", Ty::Num), lab("z", Ty::Num), lab("w", Ty::Num)], Ty::Vec(VKind::I32x4)),
    plain("simd::f32x8", &[lab("low", Ty::Vec(VKind::F32x4)), lab("high", Ty::Vec(VKind::F32x4))], Ty::Vec(VKind::F32x8)),
    plain("simd::splat_f32x4", &[lab("value", Ty::Num)], Ty::Vec(VKind::F32x4)),
    plain("simd::splat_i32x4", &[lab("value", Ty::Num)], Ty::Vec(VKind::I32x4)),
    plain("simd::splat_f32x8", &[lab("value", Ty::Num)], Ty::Vec(VKind::F32x8)),
    plain("simd::low", &[lab("vector", Ty::Vec(VKind::F32x8))], Ty::Vec(VKind::F32x4)),
    plain("simd::high", &[lab("vector", Ty::Vec(VKind::F32x8))], Ty::Vec(VKind::F32x4)),
    plain("simd::lane", &[lab("vector", Ty::Any), lab("index", Ty::Num)], Ty::Num),
    plain("simd::with_lane", &[lab("vector", Ty::Any), lab("index", Ty::Num), lab("value", Ty::Num)], Ty::Any),
    plain("simd::sum", &[lab("vector", Ty::Any)], Ty::Num),
    plain("simd::dot", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Num),
    plain("simd::min", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Any),
    plain("simd::max", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Any),
    plain("simd::abs", &[lab("vector", Ty::Any)], Ty::Any),
    plain("simd::sqrt", &[lab("vector", Ty::Any)], Ty::Any),
    plain("simd::lt", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Vec(VKind::I32x4)),
    plain("simd::le", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Vec(VKind::I32x4)),
    plain("simd::gt", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Vec(VKind::I32x4)),
    plain("simd::ge", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Vec(VKind::I32x4)),
    plain("simd::eq", &[lab("a", Ty::Any), lab("b", Ty::Any)], Ty::Vec(VKind::I32x4)),
    plain("simd::select", &[lab("mask", Ty::Vec(VKind::I32x4)), lab("yes", Ty::Any), lab("no", Ty::Any)], Ty::Any),
    plain("simd::shuffle", &[lab("vector", Ty::Any), lab("mask", Ty::Num)], Ty::Any),
    plain("simd::to_f32x4", &[lab("vector", Ty::Vec(VKind::I32x4))], Ty::Vec(VKind::F32x4)),
    plain("simd::to_i32x4", &[lab("vector", Ty::Vec(VKind::F32x4))], Ty::Vec(VKind::I32x4)),
    plain("simd::band", &[lab("a", Ty::Vec(VKind::I32x4)), lab("b", Ty::Vec(VKind::I32x4))], Ty::Vec(VKind::I32x4)),
    plain("simd::bor", &[lab("a", Ty::Vec(VKind::I32x4)), lab("b", Ty::Vec(VKind::I32x4))], Ty::Vec(VKind::I32x4)),
    plain("simd::bxor", &[lab("a", Ty::Vec(VKind::I32x4)), lab("b", Ty::Vec(VKind::I32x4))], Ty::Vec(VKind::I32x4)),
    plain("simd::shl", &[lab("vector", Ty::Vec(VKind::I32x4)), lab("bits", Ty::Num)], Ty::Vec(VKind::I32x4)),
    plain("simd::shr", &[lab("vector", Ty::Vec(VKind::I32x4)), lab("bits", Ty::Num)], Ty::Vec(VKind::I32x4)),
    plain("simd::load_f32x4", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num)], Ty::Vec(VKind::F32x4)),
    plain("simd::load_i32x4", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num)], Ty::Vec(VKind::I32x4)),
    plain("simd::load_f32x8", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num)], Ty::Vec(VKind::F32x8)),
    plain("simd::store", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("vector", Ty::Any)], Ty::Nil),
    plain("rand::seed", &[lab("seed", Ty::Num), labopt("algo", Ty::Str, Default::Str("xoshiro"))], Ty::Handle(HKind::Gen)),
    plain("rand::free", &[own("gen", Ty::Handle(HKind::Gen))], Ty::Nil),
    plain("rand::fork", &[lab("gen", Ty::Handle(HKind::Gen))], Ty::Handle(HKind::Gen)),
    plain("rand::float", &[lab("gen", Ty::Handle(HKind::Gen))], Ty::Num),
    plain("rand::bits", &[lab("gen", Ty::Handle(HKind::Gen))], Ty::Num),
    plain("rand::int", &[lab("gen", Ty::Handle(HKind::Gen)), lab("low", Ty::Num), lab("high", Ty::Num)], Ty::Num),
    plain("rand::range", &[lab("gen", Ty::Handle(HKind::Gen)), lab("low", Ty::Num), lab("high", Ty::Num)], Ty::Num),
    plain("rand::bool", &[lab("gen", Ty::Handle(HKind::Gen)), labopt("chance", Ty::Num, Default::Num(0.5))], Ty::Bool),
    plain("rand::normal", &[lab("gen", Ty::Handle(HKind::Gen)), labopt("mean", Ty::Num, Default::Num(0.0)), labopt("deviation", Ty::Num, Default::Num(1.0))], Ty::Num),
    plain("rand::exponential", &[lab("gen", Ty::Handle(HKind::Gen)), lab("rate", Ty::Num)], Ty::Num),
    plain("rand::uuid", &[lab("gen", Ty::Handle(HKind::Gen))], Ty::Str),
    plain("rand::shuffle", &[lab("gen", Ty::Handle(HKind::Gen)), lab("list", Ty::Handle(HKind::List))], Ty::Nil),
    plain("rand::pick", &[lab("gen", Ty::Handle(HKind::Gen)), lab("weights", Ty::Handle(HKind::List))], Ty::Num),
    plain("rand::fill", &[lab("gen", Ty::Handle(HKind::Gen)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("count", Ty::Num), labopt("kind", Ty::Str, Default::Str("f32"))], Ty::Nil),
    plain("rand::perlin2", &[lab("x", Ty::Num), lab("y", Ty::Num), labopt("seed", Ty::Num, Default::Num(0.0))], Ty::Num),
    plain("rand::perlin3", &[lab("x", Ty::Num), lab("y", Ty::Num), lab("z", Ty::Num), labopt("seed", Ty::Num, Default::Num(0.0))], Ty::Num),
    plain("rand::simplex2", &[lab("x", Ty::Num), lab("y", Ty::Num), labopt("seed", Ty::Num, Default::Num(0.0))], Ty::Num),
    plain("rand::fbm2", &[lab("x", Ty::Num), lab("y", Ty::Num), labopt("octaves", Ty::Num, Default::Num(4.0)), labopt("lacunarity", Ty::Num, Default::Num(2.0)), labopt("gain", Ty::Num, Default::Num(0.5)), labopt("seed", Ty::Num, Default::Num(0.0)), labopt("kind", Ty::Str, Default::Str("perlin"))], Ty::Num),
    plain("rand::noise_fill", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("width", Ty::Num), lab("height", Ty::Num), labopt("scale", Ty::Num, Default::Num(32.0)), labopt("octaves", Ty::Num, Default::Num(4.0)), labopt("seed", Ty::Num, Default::Num(0.0)), labopt("kind", Ty::Str, Default::Str("perlin"))], Ty::Nil),
    plain("raw::slice", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Handle(HKind::Block)),
    plain("trace::clock", &[lab("mode", Ty::Str)], Ty::Nil),
    plain("trace::advance", &[lab("micros", Ty::Num)], Ty::Nil),
    plain("trace::now", &[], Ty::Num),
    plain("trace::enter", &[lab("name", Ty::Str)], Ty::Nil),
    plain("trace::leave", &[], Ty::Nil),
    plain("trace::count", &[lab("name", Ty::Str), labopt("amount", Ty::Num, Default::Num(1.0))], Ty::Nil),
    plain("trace::counter", &[lab("name", Ty::Str)], Ty::Num),
    plain("trace::budget", &[lab("name", Ty::Str), lab("micros", Ty::Num)], Ty::Nil),
    plain("trace::frame", &[], Ty::Nil),
    plain("trace::frames", &[], Ty::Num),
    plain("trace::frame_micros", &[], Ty::Num),
    plain("trace::worst_micros", &[], Ty::Num),
    plain("trace::micros", &[lab("name", Ty::Str)], Ty::Num),
    plain("trace::exceeded", &[lab("name", Ty::Str)], Ty::Bool),
    plain("trace::memory", &[], Ty::Num),
    plain("trace::peak", &[], Ty::Num),
    plain("trace::reset_peak", &[], Ty::Nil),
    plain("trace::allocations", &[], Ty::Num),
    plain("trace::allocated", &[], Ty::Num),
    plain("trace::report", &[], Ty::Str),
    plain("trace::flame", &[], Ty::Str),
    plain("trace::reset", &[], Ty::Nil),
    plain("atlas::crc32", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Num),
    plain("atlas::buffer", &[labopt("capacity", Ty::Num, Default::Num(0.0))], Ty::Handle(HKind::Buffer)),
    plain("atlas::from_block", &[lab("block", Ty::Handle(HKind::Block)), labopt("offset", Ty::Num, Default::Num(0.0)), labopt("length", Ty::Num, Default::Num(-1.0))], Ty::Handle(HKind::Buffer)),
    plain("atlas::free", &[own("buffer", Ty::Handle(HKind::Buffer))], Ty::Nil),
    plain("atlas::put", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("type", Ty::Str), lab("value", Ty::Num), labopt("endian", Ty::Str, Default::Str("little"))], Ty::Nil),
    plain("atlas::get", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("type", Ty::Str), labopt("endian", Ty::Str, Default::Str("little"))], Ty::Num),
    plain("atlas::put_text", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("text", Ty::Str)], Ty::Nil),
    plain("atlas::get_text", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Str),
    plain("atlas::put_block", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Nil),
    plain("atlas::append", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Nil),
    plain("atlas::get_block", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("length", Ty::Num)], Ty::Handle(HKind::Block)),
    plain("atlas::align", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("boundary", Ty::Num)], Ty::Nil),
    plain("atlas::seek", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("position", Ty::Num)], Ty::Nil),
    plain("atlas::tell", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Num),
    plain("atlas::size", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Num),
    plain("atlas::remaining", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Num),
    plain("atlas::clear", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Nil),
    plain("atlas::compact", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Nil),
    plain("atlas::to_block", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Handle(HKind::Block)),
    plain("atlas::frame_begin", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Num),
    plain("atlas::frame_end", &[lab("buffer", Ty::Handle(HKind::Buffer)), lab("mark", Ty::Num)], Ty::Nil),
    plain("atlas::frame_ready", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Num),
    plain("atlas::frame_take", &[lab("buffer", Ty::Handle(HKind::Buffer))], Ty::Handle(HKind::Block)),
    plain("atlas::pack", &[], Ty::Handle(HKind::Archive)),
    plain("atlas::open", &[lab("block", Ty::Handle(HKind::Block))], Ty::Handle(HKind::Archive)),
    plain("atlas::archive_free", &[own("archive", Ty::Handle(HKind::Archive))], Ty::Nil),
    plain("atlas::add", &[lab("archive", Ty::Handle(HKind::Archive)), lab("name", Ty::Str), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("length", Ty::Num)], Ty::Num),
    plain("atlas::finish", &[lab("archive", Ty::Handle(HKind::Archive))], Ty::Handle(HKind::Block)),
    plain("atlas::count", &[lab("archive", Ty::Handle(HKind::Archive))], Ty::Num),
    plain("atlas::name", &[lab("archive", Ty::Handle(HKind::Archive)), lab("index", Ty::Num)], Ty::Str),
    plain("atlas::length", &[lab("archive", Ty::Handle(HKind::Archive)), lab("index", Ty::Num)], Ty::Num),
    plain("atlas::offset", &[lab("archive", Ty::Handle(HKind::Archive)), lab("index", Ty::Num)], Ty::Num),
    plain("atlas::find", &[lab("archive", Ty::Handle(HKind::Archive)), lab("name", Ty::Str)], Ty::Num),
    plain("atlas::view", &[lab("archive", Ty::Handle(HKind::Archive)), lab("index", Ty::Num)], Ty::Handle(HKind::Block)),
    plain("atlas::extract", &[lab("archive", Ty::Handle(HKind::Archive)), lab("index", Ty::Num)], Ty::Handle(HKind::Block)),
    plain("atlas::verify", &[lab("archive", Ty::Handle(HKind::Archive))], Ty::Bool),
    plain("rack::table", &[lab("columns", Ty::Str), labopt("capacity", Ty::Num, Default::Num(64.0))], Ty::Handle(HKind::Rack)),
    plain("rack::free", &[own("rack", Ty::Handle(HKind::Rack))], Ty::Nil),
    plain("rack::count", &[lab("rack", Ty::Handle(HKind::Rack))], Ty::Num),
    plain("rack::capacity", &[lab("rack", Ty::Handle(HKind::Rack))], Ty::Num),
    plain("rack::columns", &[lab("rack", Ty::Handle(HKind::Rack))], Ty::Str),
    plain("rack::column", &[lab("rack", Ty::Handle(HKind::Rack)), lab("name", Ty::Str)], Ty::Handle(HKind::Block)),
    plain("rack::spawn", &[lab("rack", Ty::Handle(HKind::Rack))], Ty::Num),
    plain("rack::despawn", &[lab("rack", Ty::Handle(HKind::Rack)), lab("entity", Ty::Num)], Ty::Nil),
    plain("rack::alive", &[lab("rack", Ty::Handle(HKind::Rack)), lab("entity", Ty::Num)], Ty::Bool),
    plain("rack::row", &[lab("rack", Ty::Handle(HKind::Rack)), lab("entity", Ty::Num)], Ty::Num),
    plain("rack::entity", &[lab("rack", Ty::Handle(HKind::Rack)), lab("row", Ty::Num)], Ty::Num),
    plain("rack::get", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str), lab("entity", Ty::Num)], Ty::Any),
    plain("rack::set", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str), lab("entity", Ty::Num), lab("value", Ty::Any)], Ty::Nil),
    plain("rack::fill", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str), lab("value", Ty::Any)], Ty::Nil),
    plain("rack::combine", &[lab("rack", Ty::Handle(HKind::Rack)), lab("target", Ty::Str), lab("source", Ty::Str), labopt("op", Ty::Str, Default::Str("add")), labopt("scale", Ty::Num, Default::Num(1.0))], Ty::Nil),
    plain("rack::scale", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str), lab("factor", Ty::Num)], Ty::Nil),
    plain("rack::sum", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str)], Ty::Num),
    plain("rack::min", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str)], Ty::Num),
    plain("rack::max", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str)], Ty::Num),
    plain("rack::dot", &[lab("rack", Ty::Handle(HKind::Rack)), lab("a", Ty::Str), lab("b", Ty::Str)], Ty::Num),
    plain("rack::sort", &[lab("rack", Ty::Handle(HKind::Rack)), lab("column", Ty::Str), labopt("descending", Ty::Bool, Default::Bool(false))], Ty::Nil),
    plain("track::decode_wav", &[lab("block", Ty::Handle(HKind::Block))], Ty::Handle(HKind::Sound)),
    plain("track::sound_from_block", &[lab("block", Ty::Handle(HKind::Block)), lab("channels", Ty::Num), lab("rate", Ty::Num), labopt("format", Ty::Str, Default::Str("f32"))], Ty::Handle(HKind::Sound)),
    plain("track::tone", &[labopt("wave", Ty::Str, Default::Str("sine")), lab("frequency", Ty::Num), lab("seconds", Ty::Num), labopt("rate", Ty::Num, Default::Num(44100.0))], Ty::Handle(HKind::Sound)),
    plain("track::sound_free", &[own("sound", Ty::Handle(HKind::Sound))], Ty::Nil),
    plain("track::sound_frames", &[lab("sound", Ty::Handle(HKind::Sound))], Ty::Num),
    plain("track::sound_rate", &[lab("sound", Ty::Handle(HKind::Sound))], Ty::Num),
    plain("track::sound_channels", &[lab("sound", Ty::Handle(HKind::Sound))], Ty::Num),
    plain("track::mixer", &[labopt("rate", Ty::Num, Default::Num(44100.0))], Ty::Handle(HKind::Mixer)),
    plain("track::mixer_free", &[own("mixer", Ty::Handle(HKind::Mixer))], Ty::Nil),
    plain("track::rate", &[lab("mixer", Ty::Handle(HKind::Mixer))], Ty::Num),
    plain("track::play", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("sound", Ty::Handle(HKind::Sound)), labopt("volume", Ty::Num, Default::Num(1.0)), labopt("pan", Ty::Num, Default::Num(0.0)), labopt("pitch", Ty::Num, Default::Num(1.0)), labopt("loop", Ty::Bool, Default::Bool(false))], Ty::Num),
    plain("track::stop", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num)], Ty::Nil),
    plain("track::stop_all", &[lab("mixer", Ty::Handle(HKind::Mixer))], Ty::Nil),
    plain("track::pause", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num)], Ty::Nil),
    plain("track::resume", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num)], Ty::Nil),
    plain("track::playing", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num)], Ty::Bool),
    plain("track::voices", &[lab("mixer", Ty::Handle(HKind::Mixer))], Ty::Num),
    plain("track::set_volume", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("track::set_pan", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("track::set_pitch", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num), lab("value", Ty::Num)], Ty::Nil),
    plain("track::master", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("volume", Ty::Num)], Ty::Nil),
    plain("track::listener", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("x", Ty::Num), lab("y", Ty::Num), labopt("z", Ty::Num, Default::Num(0.0))], Ty::Nil),
    plain("track::spatial", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("voice", Ty::Num), lab("x", Ty::Num), lab("y", Ty::Num), labopt("z", Ty::Num, Default::Num(0.0)), labopt("reference", Ty::Num, Default::Num(1.0)), labopt("rolloff", Ty::Num, Default::Num(1.0))], Ty::Nil),
    plain("track::mix", &[lab("mixer", Ty::Handle(HKind::Mixer)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("frames", Ty::Num)], Ty::Num),
    plain("track::wav", &[lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("frames", Ty::Num), labopt("rate", Ty::Num, Default::Num(44100.0)), labopt("channels", Ty::Num, Default::Num(2.0))], Ty::Handle(HKind::Block)),
    plain("track::output", &[labopt("backend", Ty::Str, Default::Str("auto")), labopt("rate", Ty::Num, Default::Num(44100.0)), labopt("latency", Ty::Num, Default::Num(50.0)), labopt("device", Ty::Str, Default::Str("default"))], Ty::Handle(HKind::Output)),
    plain("track::output_free", &[own("output", Ty::Handle(HKind::Output))], Ty::Nil),
    plain("track::output_frames", &[lab("output", Ty::Handle(HKind::Output))], Ty::Num),
    plain("track::submit", &[lab("output", Ty::Handle(HKind::Output)), lab("block", Ty::Handle(HKind::Block)), lab("offset", Ty::Num), lab("frames", Ty::Num)], Ty::Nil),
    plain("cast::device", &[labopt("backend", Ty::Str, Default::Str("auto")), labopt("threads", Ty::Num, Default::Num(0.0))], Ty::Handle(HKind::Device)),
    plain("cast::device_free", &[own("device", Ty::Handle(HKind::Device))], Ty::Nil),
    plain("cast::threads", &[lab("device", Ty::Handle(HKind::Device))], Ty::Num),
    plain("cast::backend", &[lab("device", Ty::Handle(HKind::Device))], Ty::Str),
    plain("cast::buffer", &[lab("device", Ty::Handle(HKind::Device)), lab("count", Ty::Num)], Ty::Handle(HKind::Plate)),
    plain("cast::buffer_free", &[lab("device", Ty::Handle(HKind::Device)), own("buffer", Ty::Handle(HKind::Plate))], Ty::Nil),
    plain("cast::length", &[lab("device", Ty::Handle(HKind::Device)), lab("buffer", Ty::Handle(HKind::Plate))], Ty::Num),
    plain("cast::upload", &[lab("device", Ty::Handle(HKind::Device)), lab("buffer", Ty::Handle(HKind::Plate)), lab("block", Ty::Handle(HKind::Block)), labopt("offset", Ty::Num, Default::Num(0.0)), lab("count", Ty::Num)], Ty::Nil),
    plain("cast::download", &[lab("device", Ty::Handle(HKind::Device)), lab("buffer", Ty::Handle(HKind::Plate)), lab("block", Ty::Handle(HKind::Block)), labopt("offset", Ty::Num, Default::Num(0.0))], Ty::Nil),
    plain("cast::fill", &[lab("device", Ty::Handle(HKind::Device)), lab("buffer", Ty::Handle(HKind::Plate)), lab("value", Ty::Num)], Ty::Nil),
    plain("cast::map", &[lab("device", Ty::Handle(HKind::Device)), lab("op", Ty::Str), lab("input", Ty::Handle(HKind::Plate)), lab("output", Ty::Handle(HKind::Plate))], Ty::Nil),
    plain("cast::zip", &[lab("device", Ty::Handle(HKind::Device)), lab("op", Ty::Str), lab("a", Ty::Handle(HKind::Plate)), lab("b", Ty::Handle(HKind::Plate)), lab("output", Ty::Handle(HKind::Plate))], Ty::Nil),
    plain("cast::saxpy", &[lab("device", Ty::Handle(HKind::Device)), lab("scalar", Ty::Num), lab("x", Ty::Handle(HKind::Plate)), lab("y", Ty::Handle(HKind::Plate))], Ty::Nil),
    plain("cast::reduce", &[lab("device", Ty::Handle(HKind::Device)), lab("op", Ty::Str), lab("input", Ty::Handle(HKind::Plate))], Ty::Num),
    plain("cast::matmul", &[lab("device", Ty::Handle(HKind::Device)), lab("a", Ty::Handle(HKind::Plate)), lab("b", Ty::Handle(HKind::Plate)), lab("output", Ty::Handle(HKind::Plate)), lab("m", Ty::Num), lab("k", Ty::Num), lab("n", Ty::Num)], Ty::Nil),
    plain("cast::blur", &[lab("device", Ty::Handle(HKind::Device)), lab("input", Ty::Handle(HKind::Plate)), lab("output", Ty::Handle(HKind::Plate)), lab("width", Ty::Num), lab("height", Ty::Num), labopt("radius", Ty::Num, Default::Num(1.0))], Ty::Nil),
    plain("bridge::symbol", &[req("lib", Ty::Lib), lab("name", Ty::Str)], Ty::Num),
    plain("bridge::peek", &[lab("address", Ty::Num), lab("type", Ty::Str)], Ty::Any),
    plain("bridge::poke", &[lab("address", Ty::Num), lab("type", Ty::Str), lab("value", Ty::Any)], Ty::Nil),
    plain("bridge::callback", &[lab("signature", Ty::Str), lab("function", Ty::Func)], Ty::Num),
    plain("bridge::callback_free", &[lab("address", Ty::Num)], Ty::Nil),
];

pub const RESERVED_NAMESPACES: &[&str] = &[
    "fs", "io", "eng", "ink", "brew", "react", "bridge", "raw", "host", "console", "clock", "calc", "path", "str", "json", "list", "map", "set", "queue", "stream", "wire", "strand", "simd", "rand", "trace", "atlas", "rack", "track", "cast",
];

const HOST_NAMESPACES: &[&str] = &["eng", "ink", "brew", "react"];

impl Native {
    pub fn lookup(name: &str) -> Option<Native> {
        NATIVES
            .iter()
            .position(|sig| sig.name == name)
            .map(|index| Native(index as u16))
    }

    pub fn sig(self) -> &'static NativeSig {
        &NATIVES[self.0 as usize]
    }

    pub fn name(self) -> &'static str {
        self.sig().name
    }

    pub fn arity(self) -> usize {
        self.sig().params.len()
    }

    pub fn kind(self) -> Kind {
        self.sig().kind
    }

    pub fn is_variadic(self) -> bool {
        self.sig().rest
    }

    pub fn is_ffi(self) -> bool {
        self.name().starts_with("bridge::")
    }

    pub fn is_fs(self) -> bool {
        self.name().starts_with("fs::") && self.name() != "fs::open_stream"
    }

    pub fn is_host(self) -> bool {
        self.name()
            .split_once("::")
            .is_some_and(|(namespace, _)| HOST_NAMESPACES.contains(&namespace))
    }
}

pub fn check_args(native: Native, args: &[Value]) -> Result<(), String> {
    let sig = native.sig();
    let count_ok = if sig.rest { args.len() >= sig.params.len() } else { args.len() == sig.params.len() };
    if !count_ok {
        let at_least = if sig.rest { "at least " } else { "" };
        return Err(format!(
            "{} takes {at_least}{} argument(s), got {}",
            sig.name,
            sig.params.len(),
            args.len()
        ));
    }
    for (param, value) in sig.params.iter().zip(args) {
        if !value.fits(param.ty) {
            return Err(format!(
                "{}: argument `{}` must be {}, got {}",
                sig.name,
                param.name,
                param.ty,
                value.ty()
            ));
        }
    }
    for (offset, value) in args.iter().enumerate().skip(sig.params.len()) {
        let passable = match value {
            Value::Num(_) | Value::Bool(_) | Value::Text(_) | Value::Nil | Value::Sink => true,
            Value::Handle(kind, _) => !kind.is_capability() || (*kind == HKind::Block && sig.name == "bridge::call"),
            _ => false,
        };
        if !passable {
            return Err(format!(
                "{}: argument {} must be a number, bool, string, sink or shareable handle, got {}",
                sig.name,
                offset + 1,
                value.ty()
            ));
        }
    }
    Ok(())
}

pub fn call(native: Native, args: Vec<Value>) -> Result<Value, String> {
    let name = native.name();
    if !native.is_variadic() && args.len() != native.arity() {
        return Err(format!(
            "{name} takes {} argument(s), got {}",
            native.arity(),
            args.len()
        ));
    }
    if native.is_ffi() || native.is_fs() {
        return Err(format!("{name} must be dispatched by the machine"));
    }
    if name == "io::stdout" { return Ok(Value::Sink); }
    if name.starts_with("asm::") {
        return Err(format!("{name} runs privileged instructions and exists only in freestanding builds (`fabric build --freestanding`)"));
    }
    if crate::host::pure::handles(name) {
        return crate::host::pure::call(name, &args);
    }
    if native.is_host() {
        return Err(format!("{name} must be dispatched by the machine"));
    }
    Err(format!("unknown native function '{name}'"))
}
