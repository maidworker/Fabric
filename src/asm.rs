use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Reg {
    number: u8,
    size: u8,
}

#[derive(Clone, Debug, PartialEq)]
struct Mem {
    base: Option<u8>,
    index: Option<(u8, u8)>,
    disp: i64,
    size: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
enum Operand {
    Reg(Reg),
    Imm(i64),
    Mem(Mem),
    Control(u8),
    Segment(u8),
    Xmm(u8),
    Label(String),
}

const GENERAL: [&str; 16] = ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];
const DWORD: [&str; 16] = ["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d", "r13d", "r14d", "r15d"];
const WORD: [&str; 16] = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w", "r12w", "r13w", "r14w", "r15w"];
const BYTE: [&str; 16] = ["al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b", "r12b", "r13b", "r14b", "r15b"];
const SEGMENTS: [&str; 6] = ["es", "cs", "ss", "ds", "fs", "gs"];
const CONDITIONS: [(&str, u8); 30] = [
    ("o", 0), ("no", 1), ("b", 2), ("c", 2), ("nae", 2), ("nb", 3), ("nc", 3), ("ae", 3), ("e", 4), ("z", 4), ("ne", 5), ("nz", 5),
    ("be", 6), ("na", 6), ("nbe", 7), ("a", 7), ("s", 8), ("ns", 9), ("p", 10), ("pe", 10), ("np", 11), ("po", 11),
    ("l", 12), ("nge", 12), ("nl", 13), ("ge", 13), ("le", 14), ("ng", 14), ("nle", 15), ("g", 15),
];

fn register(name: &str) -> Option<Reg> {
    for (size, table) in [(8u8, &GENERAL), (4, &DWORD), (2, &WORD), (1, &BYTE)] {
        if let Some(number) = table.iter().position(|known| *known == name) {
            return Some(Reg { number: number as u8, size });
        }
    }
    None
}

fn number(text: &str) -> Result<i64, String> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, text.trim()),
    };
    let value = if let Some(hex) = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
        u64::from_str_radix(&hex.replace('_', ""), 16).map(|value| value as i64)
    } else if let Some(bin) = digits.strip_prefix("0b") {
        u64::from_str_radix(&bin.replace('_', ""), 2).map(|value| value as i64)
    } else {
        digits.replace('_', "").parse::<i128>().map(|value| value as i64)
    }
    .map_err(|_| format!("`{text}` is not a number"))?;
    Ok(if negative { value.wrapping_neg() } else { value })
}

fn memory(text: &str, size: Option<u8>) -> Result<Mem, String> {
    let inner = text.trim().strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).ok_or_else(|| format!("`{text}` is not a memory operand"))?;
    let mut mem = Mem { base: None, index: None, disp: 0, size };
    let mut sign = 1i64;
    let mut term = String::new();
    let mut terms: Vec<(i64, String)> = Vec::new();
    for ch in inner.chars().chain(std::iter::once('+')) {
        if ch == '+' || ch == '-' {
            if !term.trim().is_empty() {
                terms.push((sign, term.trim().to_string()));
                term.clear();
            }
            sign = if ch == '-' { -1 } else { 1 };
        } else {
            term.push(ch);
        }
    }
    for (sign, term) in terms {
        if let Some((left, right)) = term.split_once('*') {
            let (left, right) = (left.trim(), right.trim());
            let (reg, scale) = match (register(left), register(right)) {
                (Some(reg), None) => (reg, number(right)?),
                (None, Some(reg)) => (reg, number(left)?),
                _ => return Err(format!("bad index `{term}`")),
            };
            if sign < 0 || !matches!(scale, 1 | 2 | 4 | 8) || reg.size != 8 || reg.number == 4 || mem.index.is_some() {
                return Err(format!("bad index `{term}`"));
            }
            mem.index = Some((reg.number, scale as u8));
        } else if let Some(reg) = register(&term) {
            if reg.size != 8 || sign < 0 {
                return Err(format!("`{term}` cannot be an address register (use a 64-bit register)"));
            }
            if mem.base.is_none() {
                mem.base = Some(reg.number);
            } else if mem.index.is_none() && reg.number != 4 {
                mem.index = Some((reg.number, 1));
            } else {
                return Err("too many registers in an address".into());
            }
        } else {
            mem.disp = mem.disp.wrapping_add(sign * number(&term)?);
        }
    }
    Ok(mem)
}

fn operand(text: &str) -> Result<Operand, String> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    let mut size = None;
    let mut rest = lower.as_str();
    for (word, bytes) in [("byte", 1u8), ("word", 2), ("dword", 4), ("qword", 8)] {
        if let Some(after) = rest.strip_prefix(word) {
            if after.starts_with(char::is_whitespace) {
                size = Some(bytes);
                rest = after.trim_start();
                if let Some(after) = rest.strip_prefix("ptr") {
                    rest = after.trim_start();
                }
                break;
            }
        }
    }
    if rest.starts_with('[') {
        return Ok(Operand::Mem(memory(rest, size)?));
    }
    if size.is_some() {
        return Err(format!("`{text}`: a size prefix needs a memory operand in brackets"));
    }
    if let Some(reg) = register(rest) {
        return Ok(Operand::Reg(reg));
    }
    if let Some(digit) = rest.strip_prefix("xmm") {
        if let Ok(index) = digit.parse::<u8>() {
            if index <= 15 {
                return Ok(Operand::Xmm(index));
            }
        }
    }
    if let Some(index) = SEGMENTS.iter().position(|known| *known == rest) {
        return Ok(Operand::Segment(index as u8));
    }
    if let Some(digit) = rest.strip_prefix("cr") {
        if let Ok(index) = digit.parse::<u8>() {
            if index <= 15 {
                return Ok(Operand::Control(index));
            }
        }
    }
    if rest.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        return Ok(Operand::Imm(number(rest)?));
    }
    if rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') && !rest.is_empty() {
        return Ok(Operand::Label(rest.to_string()));
    }
    Err(format!("cannot read the operand `{text}`"))
}

enum Rm<'a> {
    Reg(u8),
    Mem(&'a Mem),
}

struct Encoder {
    bytes: Vec<u8>,
}

impl Encoder {
    fn needs_rex_for_byte(size: u8, number: u8) -> bool {
        size == 1 && (4..8).contains(&number)
    }

    fn instruction(&mut self, size: u8, opcode: &[u8], reg: u8, rm: Rm<'_>, force_byte_rex: bool) {
        if size == 2 {
            self.bytes.push(0x66);
        }
        let mut rex = 0x40u8;
        if size == 8 {
            rex |= 8;
        }
        if reg >= 8 {
            rex |= 4;
        }
        match &rm {
            Rm::Reg(number) => {
                if *number >= 8 {
                    rex |= 1;
                }
            }
            Rm::Mem(mem) => {
                if mem.base.is_some_and(|base| base >= 8) {
                    rex |= 1;
                }
                if mem.index.is_some_and(|(index, _)| index >= 8) {
                    rex |= 2;
                }
            }
        }
        if rex != 0x40 || force_byte_rex {
            self.bytes.push(rex);
        }
        self.bytes.extend_from_slice(opcode);
        let reg = reg & 7;
        match rm {
            Rm::Reg(number) => self.bytes.push(0xC0 | (reg << 3) | (number & 7)),
            Rm::Mem(mem) => match (mem.base, mem.index) {
                (None, None) => {
                    self.bytes.push((reg << 3) | 4);
                    self.bytes.push(0x25);
                    self.bytes.extend_from_slice(&(mem.disp as i32).to_le_bytes());
                }
                (base, index) => {
                    let base_low = base.map(|base| base & 7);
                    let (mode, disp_size) = match base_low {
                        None => (0u8, 4),
                        Some(_) if mem.disp == 0 && base_low != Some(5) => (0, 0),
                        Some(_) if (-128..=127).contains(&mem.disp) => (1, 1),
                        Some(_) => (2, 4),
                    };
                    let needs_sib = index.is_some() || base_low == Some(4) || base.is_none();
                    if needs_sib {
                        self.bytes.push((mode << 6) | (reg << 3) | 4);
                        let (index_bits, scale_bits) = match index {
                            Some((index, scale)) => (index & 7, scale.trailing_zeros() as u8),
                            None => (4, 0),
                        };
                        self.bytes.push((scale_bits << 6) | (index_bits << 3) | base_low.unwrap_or(5));
                    } else {
                        self.bytes.push((mode << 6) | (reg << 3) | base_low.unwrap_or(0));
                    }
                    match disp_size {
                        1 => self.bytes.push(mem.disp as i8 as u8),
                        4 => self.bytes.extend_from_slice(&(mem.disp as i32).to_le_bytes()),
                        _ => {}
                    }
                }
            },
        }
    }

    fn immediate(&mut self, size: u8, value: i64) {
        match size {
            1 => self.bytes.push(value as u8),
            2 => self.bytes.extend_from_slice(&(value as u16).to_le_bytes()),
            _ => self.bytes.extend_from_slice(&(value as u32).to_le_bytes()),
        }
    }
}

fn fits(value: i64, size: u8) -> bool {
    match size {
        1 => (-128..=255).contains(&value),
        2 => (-32768..=65535).contains(&value),
        _ => (-(1i64 << 31)..=(1i64 << 32) - 1).contains(&value),
    }
}

fn size_of(operands: &[Operand]) -> Result<u8, String> {
    let mut found: Option<u8> = None;
    for operand in operands {
        let size = match operand {
            Operand::Reg(reg) => Some(reg.size),
            Operand::Mem(mem) => mem.size,
            _ => None,
        };
        if let Some(size) = size {
            if found.is_some_and(|known| known != size) {
                return Err("the operands have different sizes".into());
            }
            found = Some(size);
        }
    }
    found.ok_or_else(|| "the operand size is unclear; write `byte ptr`, `word ptr`, `dword ptr` or `qword ptr`".to_string())
}

fn rm_of(operand: &Operand) -> Option<Rm<'_>> {
    match operand {
        Operand::Reg(reg) => Some(Rm::Reg(reg.number)),
        Operand::Mem(mem) => Some(Rm::Mem(mem)),
        _ => None,
    }
}

fn byte_rex(operands: &[Operand]) -> bool {
    operands.iter().any(|operand| matches!(operand, Operand::Reg(reg) if Encoder::needs_rex_for_byte(reg.size, reg.number)))
}

struct Line {
    mnemonic: String,
    operands: Vec<String>,
}

enum Item {
    Bytes(Vec<u8>),
    Label(String),
    Jump { opcode: Vec<u8>, label: String },
    Align(usize),
}

fn simple(mnemonic: &str) -> Option<&'static [u8]> {
    Some(match mnemonic {
        "nop" => &[0x90],
        "hlt" => &[0xF4],
        "cli" => &[0xFA],
        "sti" => &[0xFB],
        "cld" => &[0xFC],
        "std" => &[0xFD],
        "clc" => &[0xF8],
        "stc" => &[0xF9],
        "pause" => &[0xF3, 0x90],
        "int3" => &[0xCC],
        "iretq" => &[0x48, 0xCF],
        "leave" => &[0xC9],
        "ret" | "retq" => &[0xC3],
        "pushfq" => &[0x9C],
        "popfq" => &[0x9D],
        "cpuid" => &[0x0F, 0xA2],
        "rdtsc" => &[0x0F, 0x31],
        "rdmsr" => &[0x0F, 0x32],
        "wrmsr" => &[0x0F, 0x30],
        "swapgs" => &[0x0F, 0x01, 0xF8],
        "syscall" => &[0x0F, 0x05],
        "sysretq" => &[0x48, 0x0F, 0x07],
        "ud2" => &[0x0F, 0x0B],
        "mfence" => &[0x0F, 0xAE, 0xF0],
        "lfence" => &[0x0F, 0xAE, 0xE8],
        "sfence" => &[0x0F, 0xAE, 0xF8],
        "wbinvd" => &[0x0F, 0x09],
        "clts" => &[0x0F, 0x06],
        "movsb" => &[0xA4],
        "movsq" => &[0x48, 0xA5],
        "stosb" => &[0xAA],
        "stosd" => &[0xAB],
        "stosq" => &[0x48, 0xAB],
        "lodsb" => &[0xAC],
        "lodsq" => &[0x48, 0xAD],
        _ => return None,
    })
}

fn alu_index(mnemonic: &str) -> Option<u8> {
    ["add", "or", "adc", "sbb", "and", "sub", "xor", "cmp"].iter().position(|known| *known == mnemonic).map(|index| index as u8)
}

fn shift_index(mnemonic: &str) -> Option<u8> {
    match mnemonic {
        "rol" => Some(0),
        "ror" => Some(1),
        "shl" | "sal" => Some(4),
        "shr" => Some(5),
        "sar" => Some(7),
        _ => None,
    }
}

fn unary_index(mnemonic: &str) -> Option<u8> {
    match mnemonic {
        "not" => Some(2),
        "neg" => Some(3),
        "mul" => Some(4),
        "div" => Some(6),
        "idiv" => Some(7),
        _ => None,
    }
}

fn encode(line: &Line) -> Result<Item, String> {
    let mnemonic = line.mnemonic.as_str();
    let operands: Vec<Operand> = line.operands.iter().map(|text| operand(text)).collect::<Result<_, _>>()?;
    let mut e = Encoder { bytes: Vec::new() };
    if let Some(bytes) = simple(mnemonic) {
        if !operands.is_empty() && mnemonic != "ret" && mnemonic != "retq" {
            return Err(format!("`{mnemonic}` takes no operands"));
        }
        if mnemonic == "ret" || mnemonic == "retq" {
            if let [Operand::Imm(value)] = operands.as_slice() {
                e.bytes.push(0xC2);
                e.bytes.extend_from_slice(&(*value as u16).to_le_bytes());
                return Ok(Item::Bytes(e.bytes));
            }
        }
        return Ok(Item::Bytes(bytes.to_vec()));
    }
    let shape = |count: usize| -> Result<(), String> {
        if operands.len() == count {
            Ok(())
        } else {
            Err(format!("`{mnemonic}` takes {count} operand(s)"))
        }
    };
    match mnemonic {
        "int" => {
            shape(1)?;
            let Operand::Imm(value) = &operands[0] else { return Err("`int` needs a number".into()) };
            e.bytes.extend_from_slice(&[0xCD, *value as u8]);
        }
        "jmp" | "call" => {
            shape(1)?;
            match &operands[0] {
                Operand::Label(label) => {
                    return Ok(Item::Jump { opcode: vec![if mnemonic == "jmp" { 0xE9 } else { 0xE8 }], label: label.clone() });
                }
                other => {
                    let rm = rm_of(other).ok_or("bad jump target")?;
                    if matches!(other, Operand::Reg(reg) if reg.size != 8) || matches!(other, Operand::Mem(mem) if mem.size.is_some_and(|size| size != 8)) {
                        return Err("an indirect jump or call uses a 64-bit operand".into());
                    }
                    e.instruction(4, &[0xFF], if mnemonic == "jmp" { 4 } else { 2 }, rm, false);
                }
            }
        }
        name if name.starts_with('j') && CONDITIONS.iter().any(|(known, _)| *known == &name[1..]) => {
            shape(1)?;
            let Operand::Label(label) = &operands[0] else { return Err("a conditional jump needs a label".into()) };
            let code = CONDITIONS.iter().find(|(known, _)| *known == &name[1..]).map(|(_, code)| *code).unwrap_or(0);
            return Ok(Item::Jump { opcode: vec![0x0F, 0x80 + code], label: label.clone() });
        }
        "push" | "pop" => {
            shape(1)?;
            match &operands[0] {
                Operand::Reg(reg) if reg.size == 8 => {
                    if reg.number >= 8 {
                        e.bytes.push(0x41);
                    }
                    e.bytes.push(if mnemonic == "push" { 0x50 } else { 0x58 } + (reg.number & 7));
                }
                Operand::Imm(value) if mnemonic == "push" => {
                    if (-128..=127).contains(value) {
                        e.bytes.extend_from_slice(&[0x6A, *value as u8]);
                    } else {
                        e.bytes.push(0x68);
                        e.immediate(4, *value);
                    }
                }
                Operand::Mem(mem) => e.instruction(4, if mnemonic == "push" { &[0xFF] } else { &[0x8F] }, if mnemonic == "push" { 6 } else { 0 }, Rm::Mem(mem), false),
                _ => return Err(format!("`{mnemonic}` needs a 64-bit register")),
            }
        }
        "mov" => {
            shape(2)?;
            match (&operands[0], &operands[1]) {
                (Operand::Control(cr), Operand::Reg(reg)) if reg.size == 8 => e.instruction(4, &[0x0F, 0x22], *cr, Rm::Reg(reg.number), false),
                (Operand::Reg(reg), Operand::Control(cr)) if reg.size == 8 => e.instruction(4, &[0x0F, 0x20], *cr, Rm::Reg(reg.number), false),
                (Operand::Segment(segment), Operand::Reg(reg)) if reg.size >= 2 => e.instruction(4, &[0x8E], *segment, Rm::Reg(reg.number), false),
                (Operand::Reg(reg), Operand::Segment(segment)) if reg.size >= 2 => e.instruction(4, &[0x8C], *segment, Rm::Reg(reg.number), false),
                (Operand::Reg(dst), Operand::Imm(value)) => {
                    let value = *value;
                    match dst.size {
                        8 if (0..=0xFFFF_FFFF).contains(&value) => {
                            if dst.number >= 8 {
                                e.bytes.push(0x41);
                            }
                            e.bytes.push(0xB8 + (dst.number & 7));
                            e.immediate(4, value);
                        }
                        8 if (-(1i64 << 31)..0).contains(&value) => e.instruction(8, &[0xC7], 0, Rm::Reg(dst.number), false).then_immediate(&mut e, 4, value),
                        8 => {
                            e.bytes.push(0x48 | u8::from(dst.number >= 8));
                            e.bytes.push(0xB8 + (dst.number & 7));
                            e.bytes.extend_from_slice(&value.to_le_bytes());
                        }
                        4 | 2 => {
                            if !fits(value, dst.size) {
                                return Err(format!("{value} does not fit {} bytes", dst.size));
                            }
                            if dst.size == 2 {
                                e.bytes.push(0x66);
                            }
                            if dst.number >= 8 {
                                e.bytes.push(0x41);
                            }
                            e.bytes.push(0xB8 + (dst.number & 7));
                            e.immediate(dst.size, value);
                        }
                        _ => {
                            if !fits(value, 1) {
                                return Err(format!("{value} does not fit a byte"));
                            }
                            if dst.number >= 8 {
                                e.bytes.push(0x41);
                            } else if Encoder::needs_rex_for_byte(1, dst.number) {
                                e.bytes.push(0x40);
                            }
                            e.bytes.push(0xB0 + (dst.number & 7));
                            e.bytes.push(value as u8);
                        }
                    }
                }
                (Operand::Mem(mem), Operand::Imm(value)) => {
                    let size = mem.size.ok_or("the operand size is unclear; write `dword ptr [..]` and so on")?;
                    if !fits(*value, size.min(4)) {
                        return Err(format!("{value} does not fit {size} bytes"));
                    }
                    e.instruction(size, if size == 1 { &[0xC6] } else { &[0xC7] }, 0, Rm::Mem(mem), false);
                    e.immediate(size.min(4), *value);
                }
                (dst, Operand::Reg(src)) => {
                    let rm = rm_of(dst).ok_or("bad `mov` destination")?;
                    let size = size_of(&operands)?;
                    e.instruction(size, if size == 1 { &[0x88] } else { &[0x89] }, src.number, rm, byte_rex(&operands));
                }
                (Operand::Reg(dst), Operand::Mem(mem)) => {
                    let size = size_of(&operands)?;
                    e.instruction(size, if size == 1 { &[0x8A] } else { &[0x8B] }, dst.number, Rm::Mem(mem), byte_rex(&operands));
                }
                _ => return Err("unsupported operands for `mov`".into()),
            }
        }
        "cvttsd2si" | "cvtsi2sd" | "movq" | "movsd" | "movaps" | "movups" | "movdqu" | "addsd" | "subsd" | "mulsd" | "divsd" | "sqrtsd" | "ucomisd" | "xorps" | "pxor" => {
            shape(2)?;
            let wide = |operand: &Operand| match operand {
                Operand::Reg(reg) => reg.size == 8,
                Operand::Mem(mem) => mem.size == Some(8),
                _ => false,
            };
            let (prefix, opcode, load): (Option<u8>, &[u8], bool) = match mnemonic {
                "cvttsd2si" => (Some(0xF2), &[0x0F, 0x2C], true),
                "cvtsi2sd" => (Some(0xF2), &[0x0F, 0x2A], true),
                "addsd" => (Some(0xF2), &[0x0F, 0x58], true),
                "mulsd" => (Some(0xF2), &[0x0F, 0x59], true),
                "subsd" => (Some(0xF2), &[0x0F, 0x5C], true),
                "divsd" => (Some(0xF2), &[0x0F, 0x5E], true),
                "sqrtsd" => (Some(0xF2), &[0x0F, 0x51], true),
                "ucomisd" => (Some(0x66), &[0x0F, 0x2E], true),
                "xorps" => (None, &[0x0F, 0x57], true),
                "pxor" => (Some(0x66), &[0x0F, 0xEF], true),
                "movaps" => (None, &[0x0F, 0x28], true),
                "movups" => (None, &[0x0F, 0x10], true),
                "movdqu" => (Some(0xF3), &[0x0F, 0x6F], true),
                "movsd" => (Some(0xF2), &[0x0F, 0x10], true),
                _ => (Some(0x66), &[0x0F, 0x6E], true),
            };
            let store_opcode: Option<&[u8]> = match mnemonic {
                "movups" => Some(&[0x0F, 0x11]),
                "movdqu" => Some(&[0x0F, 0x7F]),
                "movsd" => Some(&[0x0F, 0x11]),
                "movaps" => Some(&[0x0F, 0x29]),
                "movq" => Some(&[0x0F, 0x7E]),
                _ => None,
            };
            let (reg, rm_operand, opcode, rexw) = match (&operands[0], &operands[1]) {
                (Operand::Xmm(dst), source) if load => {
                    let rexw = if mnemonic == "movq" || mnemonic == "cvtsi2sd" { wide(source) } else { false };
                    (*dst, source, opcode, rexw)
                }
                (Operand::Reg(dst), Operand::Xmm(source)) if mnemonic == "cvttsd2si" => (dst.number, &operands[1], opcode, dst.size == 8),
                (destination, Operand::Xmm(source)) if store_opcode.is_some() => (*source, destination, store_opcode.unwrap_or(opcode), mnemonic == "movq" && wide(destination)),
                _ => return Err(format!("unsupported operands for `{mnemonic}`")),
            };
            let reg_is_gpr_target = matches!(&operands[0], Operand::Reg(_)) && mnemonic == "cvttsd2si";
            let rm = match rm_operand {
                Operand::Xmm(number) => Rm::Reg(*number),
                other => rm_of(other).ok_or("bad operand")?,
            };
            let _ = reg_is_gpr_target;
            if let Some(prefix) = prefix {
                if mnemonic == "movq" && !rexw {
                    return Err("`movq` moves 64-bit registers or memory".into());
                }
                e.bytes.push(prefix);
            }
            e.instruction(if rexw { 8 } else { 4 }, opcode, reg, rm, false);
        }
        "lea" => {
            shape(2)?;
            let (Operand::Reg(dst), Operand::Mem(mem)) = (&operands[0], &operands[1]) else { return Err("`lea` is `lea reg, [address]`".into()) };
            e.instruction(dst.size, &[0x8D], dst.number, Rm::Mem(mem), false);
        }
        name if alu_index(name).is_some() => {
            shape(2)?;
            let op = alu_index(name).unwrap_or(0);
            match (&operands[0], &operands[1]) {
                (dst, Operand::Imm(value)) => {
                    let rm = rm_of(dst).ok_or("bad destination")?;
                    let size = size_of(&operands[..1])?;
                    let value = *value;
                    if size == 1 {
                        if !fits(value, 1) {
                            return Err(format!("{value} does not fit a byte"));
                        }
                        e.instruction(1, &[0x80], op, rm, byte_rex(&operands[..1]));
                        e.bytes.push(value as u8);
                    } else if (-128..=127).contains(&value) {
                        e.instruction(size, &[0x83], op, rm, false);
                        e.bytes.push(value as u8);
                    } else {
                        if !fits(value, size.min(4)) {
                            return Err(format!("{value} does not fit {size} bytes"));
                        }
                        e.instruction(size, &[0x81], op, rm, false);
                        e.immediate(size.min(4), value);
                    }
                }
                (dst, Operand::Reg(src)) => {
                    let rm = rm_of(dst).ok_or("bad destination")?;
                    let size = size_of(&operands)?;
                    e.instruction(size, &[op * 8 + u8::from(size != 1)], src.number, rm, byte_rex(&operands));
                }
                (Operand::Reg(dst), Operand::Mem(mem)) => {
                    let size = size_of(&operands)?;
                    e.instruction(size, &[op * 8 + 2 + u8::from(size != 1)], dst.number, Rm::Mem(mem), byte_rex(&operands));
                }
                _ => return Err(format!("unsupported operands for `{name}`")),
            }
        }
        "test" => {
            shape(2)?;
            match (&operands[0], &operands[1]) {
                (dst, Operand::Imm(value)) => {
                    let rm = rm_of(dst).ok_or("bad destination")?;
                    let size = size_of(&operands[..1])?;
                    e.instruction(size, if size == 1 { &[0xF6] } else { &[0xF7] }, 0, rm, byte_rex(&operands[..1]));
                    e.immediate(size.min(4), *value);
                }
                (dst, Operand::Reg(src)) => {
                    let rm = rm_of(dst).ok_or("bad destination")?;
                    let size = size_of(&operands)?;
                    e.instruction(size, if size == 1 { &[0x84] } else { &[0x85] }, src.number, rm, byte_rex(&operands));
                }
                _ => return Err("unsupported operands for `test`".into()),
            }
        }
        "xchg" => {
            shape(2)?;
            let (Some(rm), Operand::Reg(src)) = (rm_of(&operands[0]), &operands[1]) else { return Err("`xchg` is `xchg r/m, reg`".into()) };
            let size = size_of(&operands)?;
            e.instruction(size, if size == 1 { &[0x86] } else { &[0x87] }, src.number, rm, byte_rex(&operands));
        }
        "inc" | "dec" => {
            shape(1)?;
            let rm = rm_of(&operands[0]).ok_or("bad operand")?;
            let size = size_of(&operands)?;
            e.instruction(size, if size == 1 { &[0xFE] } else { &[0xFF] }, u8::from(mnemonic == "dec"), rm, byte_rex(&operands));
        }
        name if unary_index(name).is_some() => {
            shape(1)?;
            let rm = rm_of(&operands[0]).ok_or("bad operand")?;
            let size = size_of(&operands)?;
            e.instruction(size, if size == 1 { &[0xF6] } else { &[0xF7] }, unary_index(name).unwrap_or(0), rm, byte_rex(&operands));
        }
        "imul" => {
            shape(2)?;
            let (Operand::Reg(dst), Some(rm)) = (&operands[0], rm_of(&operands[1])) else { return Err("`imul` is `imul reg, r/m`".into()) };
            e.instruction(dst.size, &[0x0F, 0xAF], dst.number, rm, false);
        }
        name if shift_index(name).is_some() => {
            shape(2)?;
            let op = shift_index(name).unwrap_or(0);
            let rm = rm_of(&operands[0]).ok_or("bad operand")?;
            let size = size_of(&operands[..1])?;
            let rex = byte_rex(&operands[..1]);
            match &operands[1] {
                Operand::Imm(1) => e.instruction(size, if size == 1 { &[0xD0] } else { &[0xD1] }, op, rm, rex),
                Operand::Imm(count) => {
                    e.instruction(size, if size == 1 { &[0xC0] } else { &[0xC1] }, op, rm, rex);
                    e.bytes.push(*count as u8);
                }
                Operand::Reg(reg) if reg.size == 1 && reg.number == 1 => e.instruction(size, if size == 1 { &[0xD2] } else { &[0xD3] }, op, rm, rex),
                _ => return Err("a shift count is a number or `cl`".into()),
            }
        }
        "movzx" | "movsx" | "movsxd" => {
            shape(2)?;
            let (Operand::Reg(dst), Some(rm)) = (&operands[0], rm_of(&operands[1])) else { return Err(format!("`{mnemonic}` is `{mnemonic} reg, r/m`")) };
            let source = match &operands[1] {
                Operand::Reg(reg) => reg.size,
                Operand::Mem(mem) => mem.size.ok_or("write `byte ptr` or `word ptr` on the source")?,
                _ => return Err("bad source".into()),
            };
            let opcode: Vec<u8> = match (mnemonic, source) {
                ("movzx", 1) => vec![0x0F, 0xB6],
                ("movzx", 2) => vec![0x0F, 0xB7],
                ("movsx", 1) => vec![0x0F, 0xBE],
                ("movsx", 2) => vec![0x0F, 0xBF],
                ("movsxd", 4) | ("movsx", 4) => vec![0x63],
                _ => return Err(format!("unsupported source size for `{mnemonic}`")),
            };
            e.instruction(dst.size, &opcode, dst.number, rm, byte_rex(&operands[1..]));
        }
        "in" | "out" => {
            shape(2)?;
            let (device, data) = if mnemonic == "in" { (&operands[1], &operands[0]) } else { (&operands[0], &operands[1]) };
            let Operand::Reg(data) = data else { return Err(format!("`{mnemonic}` moves `al`, `ax` or `eax`")) };
            if data.number != 0 || data.size == 8 {
                return Err(format!("`{mnemonic}` moves `al`, `ax` or `eax`"));
            }
            if data.size == 2 {
                e.bytes.push(0x66);
            }
            let wide = u8::from(data.size != 1);
            match device {
                Operand::Reg(reg) if reg.number == 2 && reg.size == 2 => e.bytes.push(if mnemonic == "in" { 0xEC } else { 0xEE } + wide),
                Operand::Imm(port) => e.bytes.extend_from_slice(&[if mnemonic == "in" { 0xE4 } else { 0xE6 } + wide, *port as u8]),
                _ => return Err("the port is `dx` or a number".into()),
            }
        }
        "lgdt" | "lidt" | "sgdt" | "sidt" | "invlpg" | "ltr" | "lldt" | "str" | "sldt" => {
            shape(1)?;
            let rm = rm_of(&operands[0]).ok_or("bad operand")?;
            let (opcode, digit): (&[u8], u8) = match mnemonic {
                "sgdt" => (&[0x0F, 0x01], 0),
                "sidt" => (&[0x0F, 0x01], 1),
                "lgdt" => (&[0x0F, 0x01], 2),
                "lidt" => (&[0x0F, 0x01], 3),
                "invlpg" => (&[0x0F, 0x01], 7),
                "sldt" => (&[0x0F, 0x00], 0),
                "str" => (&[0x0F, 0x00], 1),
                "lldt" => (&[0x0F, 0x00], 2),
                _ => (&[0x0F, 0x00], 3),
            };
            e.instruction(4, opcode, digit, rm, false);
        }
        other => return Err(format!("unknown instruction `{other}`")),
    }
    Ok(Item::Bytes(e.bytes))
}

trait ThenImmediate {
    fn then_immediate(self, encoder: &mut Encoder, size: u8, value: i64);
}

impl ThenImmediate for () {
    fn then_immediate(self, encoder: &mut Encoder, size: u8, value: i64) {
        encoder.immediate(size, value);
    }
}

fn split_operands(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '[' => {
                depth += 1;
                current.push(ch);
            }
            ']' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => parts.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts.into_iter().map(|part| part.trim().to_string()).collect()
}

fn data_directive(name: &str, rest: &str) -> Result<Vec<u8>, String> {
    let width = match name {
        ".byte" => 1,
        ".word" => 2,
        ".dword" | ".long" => 4,
        ".qword" => 8,
        _ => return Err(format!("unknown directive `{name}`")),
    };
    let mut bytes = Vec::new();
    for part in split_operands(rest) {
        let value = number(&part)?;
        bytes.extend_from_slice(&value.to_le_bytes()[..width]);
    }
    Ok(bytes)
}

pub fn assemble(source: &str) -> Result<Vec<u8>, String> {
    let mut items: Vec<Item> = Vec::new();
    for (number_of, raw) in source.lines().enumerate() {
        let located = |message: String| format!("assembly line {}: {message}", number_of + 1);
        let mut line = raw;
        for marker in [';', '#'] {
            if let Some(at) = line.find(marker) {
                line = &line[..at];
            }
        }
        let mut line = line.trim();
        while let Some((label, rest)) = line.split_once(':') {
            let label = label.trim();
            if label.is_empty() || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                break;
            }
            items.push(Item::Label(label.to_ascii_lowercase()));
            line = rest.trim();
        }
        if line.is_empty() {
            continue;
        }
        let (word, rest) = line.split_once(char::is_whitespace).map(|(word, rest)| (word, rest.trim())).unwrap_or((line, ""));
        let word = word.to_ascii_lowercase();
        if word.starts_with('.') {
            match word.as_str() {
                ".align" => {
                    let boundary = number(rest).map_err(&located)? as usize;
                    if !boundary.is_power_of_two() {
                        return Err(located(".align needs a power of two".into()));
                    }
                    items.push(Item::Align(boundary));
                }
                ".zero" => items.push(Item::Bytes(vec![0; number(rest).map_err(&located)? as usize])),
                _ => items.push(Item::Bytes(data_directive(&word, rest).map_err(&located)?)),
            }
            continue;
        }
        let mut prefixes: Vec<u8> = Vec::new();
        let (mut word, mut rest) = (word, rest.to_string());
        loop {
            let prefix = match word.as_str() {
                "lock" => 0xF0,
                "rep" | "repe" | "repz" => 0xF3,
                "repne" | "repnz" => 0xF2,
                _ => break,
            };
            prefixes.push(prefix);
            let trimmed = rest.trim().to_string();
            let (next, remainder) = trimmed.split_once(char::is_whitespace).map(|(next, remainder)| (next.to_string(), remainder.trim().to_string())).unwrap_or((trimmed, String::new()));
            word = next.to_ascii_lowercase();
            rest = remainder;
            if word.is_empty() {
                return Err(located("a prefix needs an instruction".into()));
            }
        }
        let parsed = Line { mnemonic: word, operands: split_operands(&rest) };
        let mut item = encode(&parsed).map_err(&located)?;
        if !prefixes.is_empty() {
            match &mut item {
                Item::Bytes(bytes) => {
                    let mut all = prefixes.clone();
                    all.append(bytes);
                    *bytes = all;
                }
                _ => return Err(located("a prefix cannot go before a jump".into())),
            }
        }
        items.push(item);
    }

    let mut labels: HashMap<String, usize> = HashMap::new();
    let mut at = 0usize;
    for item in &items {
        match item {
            Item::Bytes(bytes) => at += bytes.len(),
            Item::Label(name) => {
                if labels.insert(name.clone(), at).is_some() {
                    return Err(format!("the label `{name}` is defined twice"));
                }
            }
            Item::Jump { opcode, .. } => at += opcode.len() + 4,
            Item::Align(boundary) => at = at.div_ceil(*boundary) * boundary,
        }
    }
    let mut out: Vec<u8> = Vec::new();
    for item in &items {
        match item {
            Item::Bytes(bytes) => out.extend_from_slice(bytes),
            Item::Label(_) => {}
            Item::Jump { opcode, label } => {
                let target = *labels.get(&label.to_ascii_lowercase()).ok_or_else(|| format!("unknown label `{label}`"))?;
                out.extend_from_slice(opcode);
                let next = out.len() + 4;
                out.extend_from_slice(&((target as i64 - next as i64) as i32).to_le_bytes());
            }
            Item::Align(boundary) => {
                while out.len() % boundary != 0 {
                    out.push(0x90);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::assemble;

    #[test]
    fn encodes_common_kernel_instructions() {
        let cases: &[(&str, &[u8])] = &[
            ("cli", &[0xFA]),
            ("mov rax, 5", &[0xB8, 5, 0, 0, 0]),
            ("mov rax, rbx", &[0x48, 0x89, 0xD8]),
            ("mov cr3, rax", &[0x0F, 0x22, 0xD8]),
            ("mov rax, cr0", &[0x0F, 0x20, 0xC0]),
            ("mov r9, [rsp + 8]", &[0x4C, 0x8B, 0x4C, 0x24, 0x08]),
            ("mov [rbp - 8], r12", &[0x4C, 0x89, 0x65, 0xF8]),
            ("lgdt [rax]", &[0x0F, 0x01, 0x10]),
            ("out dx, al", &[0xEE]),
            ("in eax, dx", &[0xED]),
            ("push r15", &[0x41, 0x57]),
            ("iretq", &[0x48, 0xCF]),
            ("add rsp, 16", &[0x48, 0x83, 0xC4, 0x10]),
            ("xor eax, eax", &[0x31, 0xC0]),
            ("mov qword ptr [rdi + rcx*8], 0", &[0x48, 0xC7, 0x04, 0xCF, 0, 0, 0, 0]),
            ("mov byte ptr [rdi], 1", &[0xC6, 0x07, 0x01]),
            ("shl rax, 3", &[0x48, 0xC1, 0xE0, 0x03]),
            ("mov rax, -1", &[0x48, 0xC7, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF]),
            ("mov ds, ax", &[0x8E, 0xD8]),
            ("movzx eax, byte ptr [rsi]", &[0x0F, 0xB6, 0x06]),
            ("rep stosq", &[0xF3, 0x48, 0xAB]),
            ("lock xchg [rdi], eax", &[0xF0, 0x87, 0x07]),
            ("mov sil, 7", &[0x40, 0xB6, 0x07]),
        ];
        for (source, expected) in cases {
            assert_eq!(&assemble(source).unwrap(), expected, "{source}");
        }
    }

    #[test]
    fn resolves_labels() {
        let code = assemble("top:\n  dec rcx\n  jnz top\n  ret").unwrap();
        assert_eq!(code, [0x48, 0xFF, 0xC9, 0x0F, 0x85, 0xF7, 0xFF, 0xFF, 0xFF, 0xC3]);
    }

    #[test]
    fn rejects_mistakes() {
        assert!(assemble("frobnicate rax").is_err());
        assert!(assemble("mov [rax], 1").is_err());
        assert!(assemble("jmp nowhere").is_err());
    }
}


#[cfg(test)]
mod sse {
    use super::assemble;

    #[test]
    fn encodes_scalar_double_moves() {
        let cases: &[(&str, &[u8])] = &[
            ("cvttsd2si rax, xmm0", &[0xF2, 0x48, 0x0F, 0x2C, 0xC0]),
            ("cvtsi2sd xmm0, rax", &[0xF2, 0x48, 0x0F, 0x2A, 0xC0]),
            ("movq xmm1, rax", &[0x66, 0x48, 0x0F, 0x6E, 0xC8]),
            ("movq rax, xmm1", &[0x66, 0x48, 0x0F, 0x7E, 0xC8]),
            ("movsd xmm0, qword ptr [rdi]", &[0xF2, 0x0F, 0x10, 0x07]),
            ("movsd qword ptr [rdi], xmm2", &[0xF2, 0x0F, 0x11, 0x17]),
            ("addsd xmm0, xmm1", &[0xF2, 0x0F, 0x58, 0xC1]),
        ];
        for (source, expected) in cases {
            assert_eq!(&assemble(source).unwrap(), expected, "{source}");
        }
    }
}
