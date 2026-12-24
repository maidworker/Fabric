use std::collections::{BTreeMap, HashMap};

pub struct Input {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub struct Layout {
    pub base: u64,
    pub entry: Option<String>,
    pub groups: Vec<(String, Vec<String>)>,
}

pub struct Segment {
    pub vaddr: u64,
    pub data: Vec<u8>,
    pub memsz: u64,
    pub flags: u32,
}

pub struct OutSection {
    pub name: String,
    pub address: u64,
    pub size: u64,
    pub segment: usize,
    pub nobits: bool,
    pub flags: u64,
}

pub struct Image {
    pub segments: Vec<Segment>,
    pub entry: u64,
    pub symbols: BTreeMap<String, (u64, u8)>,
    pub sections: Vec<OutSection>,
}

const PAGE: u64 = 4096;
const SHF_ALLOC: u64 = 2;
const SHT_SYMTAB: u32 = 2;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHN_ABS: u16 = 0xFFF1;
const SHN_COMMON: u16 = 0xFFF2;

struct Section {
    name: String,
    kind: u32,
    flags: u64,
    offset: usize,
    size: usize,
    align: u64,
}

struct Symbol {
    name: String,
    info: u8,
    section: u16,
    value: u64,
}

struct Object {
    name: String,
    bytes: Vec<u8>,
    sections: Vec<Section>,
    symbols: Vec<Symbol>,
    relocations: Vec<(usize, Vec<(u64, u32, u32, i64)>)>,
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, String> {
    bytes.get(at..at + 2).map(|slice| u16::from_le_bytes([slice[0], slice[1]])).ok_or_else(|| "truncated object file".to_string())
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes.get(at..at + 4).map(|slice| u32::from_le_bytes(slice.try_into().unwrap_or([0; 4]))).ok_or_else(|| "truncated object file".to_string())
}

fn u64_at(bytes: &[u8], at: usize) -> Result<u64, String> {
    bytes.get(at..at + 8).map(|slice| u64::from_le_bytes(slice.try_into().unwrap_or([0; 8]))).ok_or_else(|| "truncated object file".to_string())
}

fn c_string(bytes: &[u8], at: usize) -> String {
    let tail = bytes.get(at..).unwrap_or(&[]);
    let end = tail.iter().position(|byte| *byte == 0).unwrap_or(tail.len());
    String::from_utf8_lossy(&tail[..end]).into_owned()
}

fn parse(input: &Input) -> Result<Object, String> {
    let bytes = &input.bytes;
    let fail = |message: &str| format!("{}: {message}", input.name);
    if bytes.len() < 64 || &bytes[..4] != b"\x7fELF" || bytes[4] != 2 || bytes[5] != 1 {
        return Err(fail("not a little-endian ELF64 object"));
    }
    if u16_at(bytes, 16).map_err(|e| fail(&e))? != 1 || u16_at(bytes, 18).map_err(|e| fail(&e))? != 62 {
        return Err(fail("not a relocatable x86-64 object"));
    }
    let table = u64_at(bytes, 0x28).map_err(|e| fail(&e))? as usize;
    let width = u16_at(bytes, 0x3a).map_err(|e| fail(&e))? as usize;
    let count = u16_at(bytes, 0x3c).map_err(|e| fail(&e))? as usize;
    let names_index = u16_at(bytes, 0x3e).map_err(|e| fail(&e))? as usize;
    let header = |index: usize| table + index * width;
    let names_offset = u64_at(bytes, header(names_index) + 24).map_err(|e| fail(&e))? as usize;
    let mut sections = Vec::new();
    let mut raw: Vec<(u32, u32, u32)> = Vec::new();
    for index in 0..count {
        let at = header(index);
        let name = c_string(bytes, names_offset + u32_at(bytes, at).map_err(|e| fail(&e))? as usize);
        let kind = u32_at(bytes, at + 4).map_err(|e| fail(&e))?;
        sections.push(Section {
            name,
            kind,
            flags: u64_at(bytes, at + 8).map_err(|e| fail(&e))?,
            offset: u64_at(bytes, at + 24).map_err(|e| fail(&e))? as usize,
            size: u64_at(bytes, at + 32).map_err(|e| fail(&e))? as usize,
            align: u64_at(bytes, at + 48).map_err(|e| fail(&e))?.max(1),
        });
        raw.push((kind, u32_at(bytes, at + 40).map_err(|e| fail(&e))?, u32_at(bytes, at + 44).map_err(|e| fail(&e))?));
    }
    let mut symbols = Vec::new();
    let mut relocations = Vec::new();
    for (index, section) in sections.iter().enumerate() {
        if section.kind == SHT_SYMTAB {
            let strings = &sections[raw[index].1 as usize];
            for entry in 0..section.size / 24 {
                let at = section.offset + entry * 24;
                symbols.push(Symbol {
                    name: c_string(bytes, strings.offset + u32_at(bytes, at).map_err(|e| fail(&e))? as usize),
                    info: *bytes.get(at + 4).ok_or_else(|| fail("truncated symbol table"))?,
                    section: u16_at(bytes, at + 6).map_err(|e| fail(&e))?,
                    value: u64_at(bytes, at + 8).map_err(|e| fail(&e))?,
                });
            }
        }
    }
    for (index, section) in sections.iter().enumerate() {
        if section.kind == SHT_RELA {
            let mut list = Vec::new();
            for entry in 0..section.size / 24 {
                let at = section.offset + entry * 24;
                let info = u64_at(bytes, at + 8).map_err(|e| fail(&e))?;
                list.push((u64_at(bytes, at).map_err(|e| fail(&e))?, (info & 0xFFFF_FFFF) as u32, (info >> 32) as u32, u64_at(bytes, at + 16).map_err(|e| fail(&e))? as i64));
            }
            relocations.push((raw[index].2 as usize, list));
        }
    }
    Ok(Object { name: input.name.clone(), bytes: bytes.clone(), sections, symbols, relocations })
}

fn align_up(value: u64, align: u64) -> u64 {
    value.div_ceil(align) * align
}

struct Placed {
    object: usize,
    section: usize,
    address: u64,
}

pub fn link(inputs: &[Input], layout: &Layout) -> Result<Image, String> {
    let objects: Vec<Object> = inputs.iter().map(parse).collect::<Result<_, _>>()?;
    let claimed: Vec<&str> = layout.groups.iter().flat_map(|(_, inputs)| inputs.iter().map(String::as_str)).collect();

    #[derive(Clone, Copy, PartialEq)]
    enum Class {
        Text,
        Rodata,
        InitArray,
        Data,
        Bss,
    }
    let mut buckets: Vec<(String, Class, Vec<(usize, usize)>)> = Vec::new();
    let mut named: Vec<(String, Vec<(usize, usize)>)> = vec![(".multiboot".into(), Vec::new())];
    for (output, _) in &layout.groups {
        if !named.iter().any(|(name, _)| name == output) {
            named.push((output.clone(), Vec::new()));
        }
    }
    let mut text = Vec::new();
    let mut rodata = Vec::new();
    let mut init_array = Vec::new();
    let mut data = Vec::new();
    let mut bss = Vec::new();
    for (object_index, object) in objects.iter().enumerate() {
        for (section_index, section) in object.sections.iter().enumerate() {
            if section.flags & SHF_ALLOC == 0 || section.size == 0 && section.kind != SHT_NOBITS && !section.name.starts_with(".multiboot") {
                continue;
            }
            let name = section.name.as_str();
            if name.starts_with(".eh_frame") || name.starts_with(".note") || name.starts_with(".comment") || name.starts_with(".debug") {
                continue;
            }
            let slot = (object_index, section_index);
            if name == ".multiboot" {
                named[0].1.push(slot);
            } else if let Some(group) = layout.groups.iter().find(|(_, inputs)| inputs.iter().any(|input| input == name)).map(|(output, _)| output) {
                if let Some((_, list)) = named.iter_mut().find(|(known, _)| known == group) {
                    list.push(slot);
                }
            } else if claimed.contains(&name) {
                continue;
            } else if name.starts_with(".init_array") {
                init_array.push(slot);
            } else if section.kind == SHT_NOBITS || name.starts_with(".bss") {
                bss.push(slot);
            } else if name.starts_with(".rodata") {
                rodata.push(slot);
            } else if name.starts_with(".data") {
                data.push(slot);
            } else if name.starts_with(".text") || section.flags & 4 != 0 {
                text.push(slot);
            } else if section.flags & 1 != 0 {
                data.push(slot);
            } else {
                rodata.push(slot);
            }
        }
    }
    for (name, slots) in named {
        buckets.push((name, Class::Text, slots));
    }
    buckets.push((".text".into(), Class::Text, text));
    buckets.push((".rodata".into(), Class::Rodata, rodata));
    buckets.push((".init_array".into(), Class::InitArray, init_array));
    buckets.push((".data".into(), Class::Data, data));
    buckets.push((".bss".into(), Class::Bss, bss));

    let mut placed: Vec<Placed> = Vec::new();
    let mut extents: Vec<(String, Class, u64, u64)> = Vec::new();
    let mut cursor = layout.base;
    let mut writable_start: Option<u64> = None;
    let mut bss_start = 0u64;
    let mut bss_end = 0u64;
    let mut init_start = 0u64;
    let mut init_end = 0u64;
    let mut read_end = layout.base;
    for (name, class, slots) in &buckets {
        if matches!(class, Class::Data | Class::Bss) && writable_start.is_none() {
            read_end = cursor;
            cursor = align_up(cursor, PAGE);
            writable_start = Some(cursor);
        }
        cursor = align_up(cursor, if *class == Class::InitArray { 8 } else { 16 });
        let bucket_start = cursor;
        if *class == Class::InitArray {
            init_start = cursor;
        }
        if *class == Class::Bss {
            bss_start = cursor;
        }
        for (object, section) in slots {
            let info = &objects[*object].sections[*section];
            cursor = align_up(cursor, info.align);
            placed.push(Placed { object: *object, section: *section, address: cursor });
            cursor += info.size as u64;
        }
        if *class == Class::InitArray {
            init_end = cursor;
        }
        if *class == Class::Bss {
            bss_end = cursor;
        }
        if cursor > bucket_start {
            extents.push((name.clone(), *class, bucket_start, cursor - bucket_start));
        }
    }
    if writable_start.is_none() {
        read_end = cursor;
        writable_start = Some(align_up(cursor, PAGE));
    }
    let end = cursor;
    let writable_start = writable_start.unwrap_or(end);

    let address_of: HashMap<(usize, usize), u64> = placed.iter().map(|slot| ((slot.object, slot.section), slot.address)).collect();
    let mut globals: HashMap<String, u64> = HashMap::new();
    let mut kinds: HashMap<String, u8> = HashMap::new();
    for (object_index, object) in objects.iter().enumerate() {
        for symbol in &object.symbols {
            let binding = symbol.info >> 4;
            if binding == 0 || symbol.name.is_empty() || symbol.section == 0 || (symbol.info & 0xf) == 3 {
                continue;
            }
            let address = match symbol.section {
                SHN_ABS => symbol.value,
                SHN_COMMON => return Err(format!("{}: common symbol `{}` is not supported; define it in .bss", object.name, symbol.name)),
                section => match address_of.get(&(object_index, section as usize)) {
                    Some(base) => base + symbol.value,
                    None => continue,
                },
            };
            kinds.insert(symbol.name.clone(), symbol.info);
            if let Some(previous) = globals.insert(symbol.name.clone(), address) {
                if binding == 1 && previous != address {
                    return Err(format!("the symbol `{}` is defined more than once", symbol.name));
                }
            }
        }
    }
    for (name, value) in [("__bss_start", bss_start), ("__bss_end", bss_end), ("_end", end), ("__init_array_start", init_start), ("__init_array_end", init_end)] {
        globals.entry(name.to_string()).or_insert(value);
    }

    let mut file_data: Vec<u8> = vec![0; (read_end - layout.base) as usize];
    let mut writable: Vec<u8> = Vec::new();
    for slot in &placed {
        let object = &objects[slot.object];
        let section = &object.sections[slot.section];
        if section.kind == SHT_NOBITS {
            continue;
        }
        let mut bytes = object.bytes.get(section.offset..section.offset + section.size).ok_or_else(|| format!("{}: truncated section {}", object.name, section.name))?.to_vec();
        for (target, list) in &object.relocations {
            if *target != slot.section {
                continue;
            }
            for (offset, kind, symbol_index, addend) in list {
                let symbol = object.symbols.get(*symbol_index as usize).ok_or_else(|| format!("{}: bad relocation symbol", object.name))?;
                let value = if (symbol.info & 0xf) == 3 {
                    address_of.get(&(slot.object, symbol.section as usize)).copied().ok_or_else(|| format!("{}: relocation against a discarded section", object.name))?
                } else if symbol.section != 0 && symbol.section != SHN_COMMON && symbol.info >> 4 == 0 {
                    match symbol.section {
                        SHN_ABS => symbol.value,
                        section => address_of.get(&(slot.object, section as usize)).map(|base| base + symbol.value).ok_or_else(|| format!("{}: relocation against a discarded section", object.name))?,
                    }
                } else {
                    match globals.get(&symbol.name) {
                        Some(address) => *address,
                        None if symbol.info >> 4 == 2 => 0,
                        None => return Err(format!("undefined symbol `{}` referenced from {}", symbol.name, object.name)),
                    }
                };
                let place = slot.address + offset;
                let at = *offset as usize;
                let target_value = (value as i64).wrapping_add(*addend);
                let room = 8.min(bytes.len().saturating_sub(at));
                let slice = bytes.get_mut(at..at + room).ok_or_else(|| format!("{}: relocation outside its section", object.name))?;
                match kind {
                    0 => {}
                    1 => slice.get_mut(..8).ok_or("relocation outside its section")?.copy_from_slice(&(target_value as u64).to_le_bytes()),
                    2 | 4 => {
                        let relative = target_value.wrapping_sub(place as i64);
                        let narrow = i32::try_from(relative).map_err(|_| format!("{}: a 32-bit relative reference to `{}` is out of range", object.name, symbol.name))?;
                        slice.get_mut(..4).ok_or("relocation outside its section")?.copy_from_slice(&narrow.to_le_bytes());
                    }
                    10 => {
                        let narrow = u32::try_from(target_value).map_err(|_| format!("{}: the address of `{}` does not fit 32 bits", object.name, symbol.name))?;
                        slice.get_mut(..4).ok_or("relocation outside its section")?.copy_from_slice(&narrow.to_le_bytes());
                    }
                    11 => {
                        let narrow = i32::try_from(target_value).map_err(|_| format!("{}: the address of `{}` does not fit a signed 32-bit field", object.name, symbol.name))?;
                        slice.get_mut(..4).ok_or("relocation outside its section")?.copy_from_slice(&narrow.to_le_bytes());
                    }
                    24 => slice.get_mut(..8).ok_or("relocation outside its section")?.copy_from_slice(&target_value.wrapping_sub(place as i64).to_le_bytes()),
                    other => return Err(format!("{}: unsupported relocation type {other} (the built-in linker handles absolute and relative 32/64-bit references)", object.name)),
                }
            }
        }
        if slot.address < writable_start {
            let start = (slot.address - layout.base) as usize;
            file_data[start..start + bytes.len()].copy_from_slice(&bytes);
        } else {
            let start = (slot.address - writable_start) as usize;
            if writable.len() < start + bytes.len() {
                writable.resize(start + bytes.len(), 0);
            }
            writable[start..start + bytes.len()].copy_from_slice(&bytes);
        }
    }

    let entry = match &layout.entry {
        Some(name) => *globals.get(name).ok_or_else(|| format!("the entry symbol `{name}` is not defined"))?,
        None => layout.base,
    };
    let mut segments = vec![Segment { vaddr: layout.base, memsz: file_data.len() as u64, data: file_data, flags: 5 }];
    if end > writable_start || !writable.is_empty() {
        segments.push(Segment { vaddr: writable_start, memsz: end - writable_start, data: writable, flags: 6 });
    }
    let sections = extents
        .into_iter()
        .map(|(name, class, address, size)| OutSection {
            name,
            address,
            size,
            segment: usize::from(address >= writable_start),
            nobits: class == Class::Bss,
            flags: match class {
                Class::Text => 6,
                Class::Rodata | Class::InitArray => 2,
                _ => 3,
            },
        })
        .collect();
    Ok(Image { segments, entry, symbols: globals.into_iter().map(|(name, address)| { let info = kinds.get(&name).copied().unwrap_or(0x10); (name, (address, info)) }).collect(), sections })
}

impl Image {
    fn layout_offsets(&self, headers: usize) -> Vec<usize> {
        let mut offset = align_up(headers as u64, PAGE) as usize;
        let mut offsets = Vec::new();
        for segment in &self.segments {
            let wanted = (segment.vaddr % PAGE) as usize;
            offset = align_up(offset as u64, PAGE) as usize + wanted;
            offsets.push(offset);
            offset += segment.data.len();
        }
        offsets
    }

    pub fn elf64(&self) -> Vec<u8> {
        let headers = 64 + 56 * self.segments.len();
        let offsets = self.layout_offsets(headers);
        let mut out = vec![0u8; headers];
        out[..4].copy_from_slice(b"\x7fELF");
        out[4] = 2;
        out[5] = 1;
        out[6] = 1;
        out[16..18].copy_from_slice(&2u16.to_le_bytes());
        out[18..20].copy_from_slice(&62u16.to_le_bytes());
        out[20..24].copy_from_slice(&1u32.to_le_bytes());
        out[24..32].copy_from_slice(&self.entry.to_le_bytes());
        out[32..40].copy_from_slice(&64u64.to_le_bytes());
        out[52..54].copy_from_slice(&64u16.to_le_bytes());
        out[54..56].copy_from_slice(&56u16.to_le_bytes());
        out[56..58].copy_from_slice(&(self.segments.len() as u16).to_le_bytes());
        out[58..60].copy_from_slice(&64u16.to_le_bytes());
        for (index, (segment, offset)) in self.segments.iter().zip(&offsets).enumerate() {
            let at = 64 + index * 56;
            out[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
            out[at + 4..at + 8].copy_from_slice(&segment.flags.to_le_bytes());
            out[at + 8..at + 16].copy_from_slice(&(*offset as u64).to_le_bytes());
            out[at + 16..at + 24].copy_from_slice(&segment.vaddr.to_le_bytes());
            out[at + 24..at + 32].copy_from_slice(&segment.vaddr.to_le_bytes());
            out[at + 32..at + 40].copy_from_slice(&(segment.data.len() as u64).to_le_bytes());
            out[at + 40..at + 48].copy_from_slice(&segment.memsz.to_le_bytes());
            out[at + 48..at + 56].copy_from_slice(&PAGE.to_le_bytes());
        }
        for (segment, offset) in self.segments.iter().zip(&offsets) {
            if out.len() < *offset {
                out.resize(*offset, 0);
            }
            out.extend_from_slice(&segment.data);
        }
        self.append_symbols(&mut out, &offsets);
        out
    }

    fn append_symbols(&self, out: &mut Vec<u8>, offsets: &[usize]) {
        let mut names = vec![0u8];
        let mut add_name = |names: &mut Vec<u8>, text: &str| -> u32 {
            let at = names.len() as u32;
            names.extend_from_slice(text.as_bytes());
            names.push(0);
            at
        };
        let mut shstr = vec![0u8];
        let mut headers: Vec<[u8; 64]> = vec![[0u8; 64]];
        let header = |name: u32, kind: u32, flags: u64, address: u64, offset: u64, size: u64, link: u32, info: u32, align: u64, entsize: u64| -> [u8; 64] {
            let mut bytes = [0u8; 64];
            bytes[0..4].copy_from_slice(&name.to_le_bytes());
            bytes[4..8].copy_from_slice(&kind.to_le_bytes());
            bytes[8..16].copy_from_slice(&flags.to_le_bytes());
            bytes[16..24].copy_from_slice(&address.to_le_bytes());
            bytes[24..32].copy_from_slice(&offset.to_le_bytes());
            bytes[32..40].copy_from_slice(&size.to_le_bytes());
            bytes[40..44].copy_from_slice(&link.to_le_bytes());
            bytes[44..48].copy_from_slice(&info.to_le_bytes());
            bytes[48..56].copy_from_slice(&align.to_le_bytes());
            bytes[56..64].copy_from_slice(&entsize.to_le_bytes());
            bytes
        };
        for section in &self.sections {
            let segment = &self.segments[section.segment];
            let offset = offsets[section.segment] as u64 + (section.address - segment.vaddr);
            let name = add_name(&mut shstr, &section.name);
            headers.push(header(name, if section.nobits { 8 } else { 1 }, section.flags, section.address, offset, section.size, 0, 0, 16, 0));
        }
        let mut symbols: Vec<u8> = vec![0; 24];
        for (name, (address, info)) in &self.symbols {
            let index = self.sections.iter().position(|section| *address >= section.address && *address <= section.address + section.size).map(|index| index + 1).unwrap_or(0xFFF1) as u16;
            let at = add_name(&mut names, name);
            symbols.extend_from_slice(&at.to_le_bytes());
            symbols.push(if info >> 4 == 0 { 0x10 | (info & 0xf) } else { *info });
            symbols.push(0);
            symbols.extend_from_slice(&index.to_le_bytes());
            symbols.extend_from_slice(&address.to_le_bytes());
            symbols.extend_from_slice(&0u64.to_le_bytes());
        }
        let symtab_at = out.len() as u64;
        out.extend_from_slice(&symbols);
        let strtab_at = out.len() as u64;
        out.extend_from_slice(&names);
        let symtab_index = headers.len() as u32;
        let symtab_name = add_name(&mut shstr, ".symtab");
        let strtab_name = add_name(&mut shstr, ".strtab");
        let shstr_name = add_name(&mut shstr, ".shstrtab");
        headers.push(header(symtab_name, 2, 0, 0, symtab_at, symbols.len() as u64, symtab_index + 1, 1, 8, 24));
        headers.push(header(strtab_name, 3, 0, 0, strtab_at, names.len() as u64, 0, 0, 1, 0));
        let shstr_at = out.len() as u64;
        out.extend_from_slice(&shstr);
        headers.push(header(shstr_name, 3, 0, 0, shstr_at, shstr.len() as u64, 0, 0, 1, 0));
        while out.len() % 8 != 0 {
            out.push(0);
        }
        let table = out.len() as u64;
        for entry in &headers {
            out.extend_from_slice(entry);
        }
        out[40..48].copy_from_slice(&table.to_le_bytes());
        out[58..60].copy_from_slice(&64u16.to_le_bytes());
        out[60..62].copy_from_slice(&(headers.len() as u16).to_le_bytes());
        out[62..64].copy_from_slice(&((headers.len() - 1) as u16).to_le_bytes());
    }

    pub fn elf32(&self) -> Result<Vec<u8>, String> {
        if self.segments.iter().any(|segment| segment.vaddr + segment.memsz > u64::from(u32::MAX)) || self.entry > u64::from(u32::MAX) {
            return Err("the image does not fit below 4 GiB, so it cannot be an ELF32 container".into());
        }
        let headers = 52 + 32 * self.segments.len();
        let offsets = self.layout_offsets(headers);
        let mut out = vec![0u8; headers];
        out[..4].copy_from_slice(b"\x7fELF");
        out[4] = 1;
        out[5] = 1;
        out[6] = 1;
        out[16..18].copy_from_slice(&2u16.to_le_bytes());
        out[18..20].copy_from_slice(&3u16.to_le_bytes());
        out[20..24].copy_from_slice(&1u32.to_le_bytes());
        out[24..28].copy_from_slice(&(self.entry as u32).to_le_bytes());
        out[28..32].copy_from_slice(&52u32.to_le_bytes());
        out[40..42].copy_from_slice(&52u16.to_le_bytes());
        out[42..44].copy_from_slice(&32u16.to_le_bytes());
        out[44..46].copy_from_slice(&(self.segments.len() as u16).to_le_bytes());
        out[46..48].copy_from_slice(&40u16.to_le_bytes());
        for (index, (segment, offset)) in self.segments.iter().zip(&offsets).enumerate() {
            let at = 52 + index * 32;
            out[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
            out[at + 4..at + 8].copy_from_slice(&(*offset as u32).to_le_bytes());
            out[at + 8..at + 12].copy_from_slice(&(segment.vaddr as u32).to_le_bytes());
            out[at + 12..at + 16].copy_from_slice(&(segment.vaddr as u32).to_le_bytes());
            out[at + 16..at + 20].copy_from_slice(&(segment.data.len() as u32).to_le_bytes());
            out[at + 20..at + 24].copy_from_slice(&(segment.memsz as u32).to_le_bytes());
            out[at + 24..at + 28].copy_from_slice(&segment.flags.to_le_bytes());
            out[at + 28..at + 32].copy_from_slice(&(PAGE as u32).to_le_bytes());
        }
        for (segment, offset) in self.segments.iter().zip(&offsets) {
            if out.len() < *offset {
                out.resize(*offset, 0);
            }
            out.extend_from_slice(&segment.data);
        }
        out.resize(out.len().next_multiple_of(4), 0);
        let section_table = out.len() as u32;
        out.resize(out.len() + 40, 0);
        out[32..36].copy_from_slice(&section_table.to_le_bytes());
        out[48..50].copy_from_slice(&1u16.to_le_bytes());
        Ok(out)
    }

    pub fn binary(&self) -> Vec<u8> {
        let Some(first) = self.segments.first() else { return Vec::new() };
        let mut out = Vec::new();
        for segment in &self.segments {
            let at = (segment.vaddr - first.vaddr) as usize;
            if out.len() < at {
                out.resize(at, 0);
            }
            out.extend_from_slice(&segment.data);
        }
        out
    }
}
