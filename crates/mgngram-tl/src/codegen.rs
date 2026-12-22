// Rust code generation from TL schemas.
//
// Every type constructor becomes a variant of an enum named after its result
// type, grouped into modules by TL namespace. Every function becomes a
// struct implementing [`crate::ser::TlFunction`] with its typed response.
// Generated code also carries a roundtrip test per enum variant and per
// function, built from sample field values.

use crate::schema::{Constructor, Param, Schema};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

/// Generates the full Rust module for the given schemas.
#[must_use]
pub fn generate(schemas: &[Schema]) -> String {
    let constructors: Vec<&Constructor> = schemas
        .iter()
        .flat_map(|schema| schema.constructors.iter())
        .collect();
    let types: Vec<&Constructor> = constructors
        .iter()
        .copied()
        .filter(|c| !c.is_function)
        .collect();
    let functions: Vec<&Constructor> = constructors
        .iter()
        .copied()
        .filter(|c| c.is_function)
        .collect();

    let mut out = String::new();
    out.push_str("// Generated from the vendored TL schemas by mgngram-tl codegen.\n");
    out.push_str("// Do not edit by hand; edit the schema or the generator instead.\n\n");
    out.push_str("use crate::ser::{\n");
    out.push_str("    read_bytes, write_bytes, Error, RawObject,\n");
    out.push_str("    Reader, TlDeserialize, TlFunction, TlSerialize, VECTOR_ID,\n");
    out.push_str("};\n\n");

    generate_types(&mut out, &types);
    generate_functions(&mut out, &functions);
    generate_tests(&mut out, &types, &functions);
    out
}

fn generate_types(out: &mut String, types: &[&Constructor]) {
    let mut by_result: BTreeMap<&str, Vec<&Constructor>> = BTreeMap::new();
    for constructor in types {
        by_result
            .entry(constructor.result.as_str())
            .or_default()
            .push(constructor);
    }
    let defaults = default_variants(&by_result);

    out.push_str("pub mod types {\n");
    out.push_str("    #[allow(unused_imports)]\n    use super::*;\n\n");
    out.push_str("    pub use crate::core::{FutureSalt, FutureSalts};\n");
    // The schema references WalletStakingAction while its constructors
    // declare the result as wallet.StakingAction; alias the two spellings.
    out.push_str("    pub type WalletStakingAction = wallet::StakingAction;\n\n");
    let mut namespaces: BTreeMap<Option<&str>, Vec<(&str, &Vec<&Constructor>)>> = BTreeMap::new();
    for (result, variants) in &by_result {
        namespaces
            .entry(namespace_of(result))
            .or_default()
            .push((result, variants));
    }
    for (namespace, enums) in &namespaces {
        let indent = if namespace.is_some() {
            "        "
        } else {
            "    "
        };
        if let Some(namespace) = namespace {
            let _ = writeln!(out, "    pub mod {namespace} {{");
            out.push_str("        #[allow(unused_imports)]\n        use super::super::*;\n\n");
        }
        for (result, variants) in enums {
            generate_enum(out, result, variants, defaults[result], indent);
        }
        if namespace.is_some() {
            out.push_str("    }\n\n");
        }
    }
    out.push_str("}\n\n");
}

#[allow(clippy::too_many_lines)]
fn generate_enum(
    out: &mut String,
    result: &str,
    variants: &[&Constructor],
    default_variant: &Constructor,
    indent: &str,
) {
    let name = pascal(local_name(result));
    let _ = writeln!(out, "{indent}/// TL type `{result}`.");
    let _ = writeln!(out, "{indent}#[derive(Debug, Clone, PartialEq)]");
    let _ = writeln!(out, "{indent}pub enum {name} {{");
    for variant in variants {
        let _ = writeln!(
            out,
            "{indent}    /// TL constructor `{}` (#{:08x}).",
            variant.name, variant.id
        );
        let fields = field_list(variant);
        if fields.is_empty() {
            let _ = writeln!(out, "{indent}    {},", variant_name(variant));
        } else {
            let _ = writeln!(out, "{indent}    {} {{", variant_name(variant));
            for (field, ty) in &fields {
                let _ = writeln!(out, "{indent}        {field}: {ty},");
            }
            let _ = writeln!(out, "{indent}    }},");
        }
    }
    let _ = writeln!(out, "{indent}}}\n");

    // Default: the terminating variant chosen by default_variants().
    let _ = writeln!(out, "{indent}impl Default for {name} {{");
    let _ = writeln!(out, "{indent}    fn default() -> Self {{");
    let fields = sample_fields(default_variant, false);
    if fields.is_empty() {
        let _ = writeln!(
            out,
            "{indent}        Self::{}",
            variant_name(default_variant)
        );
    } else {
        let _ = writeln!(
            out,
            "{indent}        Self::{} {{",
            variant_name(default_variant)
        );
        for (field, value) in &fields {
            let _ = writeln!(out, "{indent}            {field}: {value},");
        }
        let _ = writeln!(out, "{indent}        }}");
    }
    let _ = writeln!(out, "{indent}    }}");
    let _ = writeln!(out, "{indent}}}\n");

    // Serialize.
    let _ = writeln!(out, "{indent}impl TlSerialize for {name} {{");
    let _ = writeln!(out, "{indent}    fn serialize(&self, out: &mut Vec<u8>) {{");
    let _ = writeln!(out, "{indent}        match self {{");
    for variant in variants {
        let bindings: Vec<String> = real_params(variant)
            .iter()
            .map(|param| format!("{}: {}", field_name(&param.name), binding_name(&param.name)))
            .collect();
        if bindings.is_empty() {
            let _ = writeln!(
                out,
                "{indent}            Self::{} => {{",
                variant_name(variant)
            );
        } else {
            let _ = writeln!(
                out,
                "{indent}            Self::{} {{ {} }} => {{",
                variant_name(variant),
                bindings.join(", ")
            );
        }
        let _ = writeln!(
            out,
            "{indent}                out.extend_from_slice(&{:#010x}u32.to_le_bytes());",
            variant.id
        );
        write_body(out, variant, &format!("{indent}                "));
        let _ = writeln!(out, "{indent}            }}");
    }
    let _ = writeln!(out, "{indent}        }}");
    let _ = writeln!(out, "{indent}    }}");
    let _ = writeln!(out, "{indent}}}\n");

    // Deserialize.
    let _ = writeln!(out, "{indent}impl TlDeserialize for {name} {{");
    let _ = writeln!(
        out,
        "{indent}    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {{"
    );
    let _ = writeln!(out, "{indent}        match reader.read_u32()? {{");
    for variant in variants {
        let _ = writeln!(out, "{indent}            {:#010x} => {{", variant.id);
        read_body(out, variant, &format!("{indent}                "));
        let bindings: Vec<String> = real_params(variant)
            .iter()
            .map(|param| format!("{}: {}", field_name(&param.name), binding_name(&param.name)))
            .collect();
        if bindings.is_empty() {
            let _ = writeln!(
                out,
                "{indent}                Ok(Self::{})",
                variant_name(variant)
            );
        } else {
            let _ = writeln!(
                out,
                "{indent}                Ok(Self::{} {{ {} }})",
                variant_name(variant),
                bindings.join(", ")
            );
        }
        let _ = writeln!(out, "{indent}            }}");
    }
    let _ = writeln!(
        out,
        "{indent}            other => Err(Error::UnknownConstructor(other)),"
    );
    let _ = writeln!(out, "{indent}        }}");
    let _ = writeln!(out, "{indent}    }}");
    let _ = writeln!(out, "{indent}}}\n");
}

fn generate_functions(out: &mut String, functions: &[&Constructor]) {
    out.push_str("pub mod functions {\n");
    out.push_str("    #[allow(unused_imports)]\n    use super::*;\n\n");
    let mut namespaces: BTreeMap<Option<&str>, Vec<&Constructor>> = BTreeMap::new();
    for function in functions {
        namespaces
            .entry(namespace_of(&function.name))
            .or_default()
            .push(function);
    }
    for (namespace, items) in &namespaces {
        let indent = if namespace.is_some() {
            "        "
        } else {
            "    "
        };
        if let Some(namespace) = namespace {
            let _ = writeln!(out, "    pub mod {namespace} {{");
            out.push_str("        #[allow(unused_imports)]\n        use super::super::*;\n\n");
        }
        for function in items {
            generate_function(out, function, indent);
        }
        if namespace.is_some() {
            out.push_str("    }\n\n");
        }
    }
    out.push_str("}\n\n");
}

fn generate_function(out: &mut String, function: &Constructor, indent: &str) {
    let name = pascal(local_name(&function.name));
    let generic = function.params.iter().any(|param| param.ty == "!X");
    let generics = if generic { "<Q>" } else { "" };
    let _ = writeln!(
        out,
        "{indent}/// TL function `{}` (#{:08x}).",
        function.name, function.id
    );
    let _ = writeln!(out, "{indent}#[derive(Debug, Clone, PartialEq, Default)]");
    let _ = writeln!(out, "{indent}pub struct {name}{generics} {{");
    for (field, ty) in field_list(function) {
        let _ = writeln!(out, "{indent}    pub {field}: {ty},");
    }
    let _ = writeln!(out, "{indent}}}\n");

    let bounds = if generic { "<Q: TlSerialize>" } else { "" };
    let _ = writeln!(
        out,
        "{indent}impl{bounds} TlSerialize for {name}{generics} {{"
    );
    let _ = writeln!(out, "{indent}    fn serialize(&self, out: &mut Vec<u8>) {{");
    let _ = writeln!(
        out,
        "{indent}        out.extend_from_slice(&{:#010x}u32.to_le_bytes());",
        function.id
    );
    // Bind fields by reference under their field names for write_body.
    for param in real_params(function) {
        let field = field_name(&param.name);
        let binding = binding_name(&param.name);
        let _ = writeln!(out, "{indent}        let {binding} = &self.{field};");
    }
    write_body(out, function, &format!("{indent}        "));
    let _ = writeln!(out, "{indent}    }}");
    let _ = writeln!(out, "{indent}}}\n");

    let bounds = if generic { "<Q: TlDeserialize>" } else { "" };
    let _ = writeln!(
        out,
        "{indent}impl{bounds} TlDeserialize for {name}{generics} {{"
    );
    let _ = writeln!(
        out,
        "{indent}    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {{"
    );
    let _ = writeln!(out, "{indent}        reader.enter()?;");
    let _ = writeln!(
        out,
        "{indent}        let result = Self::deserialize_inner(reader);"
    );
    let _ = writeln!(out, "{indent}        reader.leave();");
    let _ = writeln!(out, "{indent}        result");
    let _ = writeln!(out, "{indent}    }}");
    let _ = writeln!(out, "{indent}}}");
    let _ = writeln!(out, "{indent}impl{bounds} {name}{generics} {{");
    let _ = writeln!(
        out,
        "{indent}    fn deserialize_inner(reader: &mut Reader<'_>) -> Result<Self, Error> {{"
    );
    let _ = writeln!(out, "{indent}        let id = reader.read_u32()?;");
    let _ = writeln!(out, "{indent}        if id != {:#010x} {{", function.id);
    let _ = writeln!(
        out,
        "{indent}            return Err(Error::UnknownConstructor(id));"
    );
    let _ = writeln!(out, "{indent}        }}");
    read_body(out, function, &format!("{indent}        "));
    let bindings: Vec<String> = real_params(function)
        .iter()
        .map(|param| format!("{}: {}", field_name(&param.name), binding_name(&param.name)))
        .collect();
    let _ = writeln!(
        out,
        "{indent}        Ok(Self {{ {} }})",
        bindings.join(", ")
    );
    let _ = writeln!(out, "{indent}    }}");
    let _ = writeln!(out, "{indent}}}\n");

    if generic {
        let _ = writeln!(
            out,
            "{indent}impl<Q: TlFunction> TlFunction for {name}<Q> {{"
        );
        let _ = writeln!(out, "{indent}    const ID: u32 = {:#010x};", function.id);
        let _ = writeln!(out, "{indent}    type Response = Q::Response;");
    } else {
        let _ = writeln!(out, "{indent}impl TlFunction for {name} {{");
        let _ = writeln!(out, "{indent}    const ID: u32 = {:#010x};", function.id);
        let _ = writeln!(
            out,
            "{indent}    type Response = {};",
            response_type(&function.result)
        );
    }
    let _ = writeln!(out, "{indent}}}\n");
}

/// Writes the field-serialization statements for one constructor. Field
/// bindings must already exist as references under their field names.
fn write_body(out: &mut String, constructor: &Constructor, indent: &str) {
    for flags_name in flag_fields(constructor) {
        let mut terms: Vec<String> = Vec::new();
        for param in real_params(constructor) {
            if param.flag_field.as_deref() == Some(flags_name.as_str()) {
                let bit = param.flag_bit.unwrap_or(0);
                let field = binding_name(&param.name);
                let present = if param.ty == "true" {
                    format!("*{field}")
                } else {
                    format!("{field}.is_some()")
                };
                terms.push(format!("if {present} {{ 1u32 << {bit} }} else {{ 0 }}"));
            }
        }
        let value = if terms.is_empty() {
            "0u32".to_owned()
        } else {
            terms.join(" | ")
        };
        let _ = writeln!(out, "{indent}let {flags_name}_value: u32 = {value};");
    }
    for param in &constructor.params {
        if param.ty == "#" {
            let _ = writeln!(
                out,
                "{indent}out.extend_from_slice(&{}_value.to_le_bytes());",
                param.name
            );
            continue;
        }
        let field = binding_name(&param.name);
        if param.ty == "true" {
            continue;
        }
        if param.flag_field.is_some() {
            let _ = writeln!(out, "{indent}if let Some(value) = {field} {{");
            write_value(out, "value", &param.ty, &format!("{indent}    "), 0);
            let _ = writeln!(out, "{indent}}}");
        } else {
            write_value(out, field.as_str(), &param.ty, indent, 0);
        }
    }
}

/// Writes statements serializing `expr` (a reference) as TL type `ty`.
fn write_value(out: &mut String, expr: &str, ty: &str, indent: &str, depth: usize) {
    if let Some(inner) = strip_vector(ty, "Vector") {
        let item = format!("item{depth}");
        let _ = writeln!(
            out,
            "{indent}out.extend_from_slice(&VECTOR_ID.to_le_bytes());"
        );
        let _ = writeln!(
            out,
            "{indent}out.extend_from_slice(&u32::try_from({expr}.len()).unwrap_or(u32::MAX).to_le_bytes());"
        );
        let _ = writeln!(out, "{indent}for {item} in {expr} {{");
        write_value(out, &item, inner, &format!("{indent}    "), depth + 1);
        let _ = writeln!(out, "{indent}}}");
    } else if let Some(inner) = strip_vector(ty, "vector") {
        let item = format!("item{depth}");
        let _ = writeln!(
            out,
            "{indent}out.extend_from_slice(&u32::try_from({expr}.len()).unwrap_or(u32::MAX).to_le_bytes());"
        );
        let _ = writeln!(out, "{indent}for {item} in {expr} {{");
        write_value(out, &item, inner, &format!("{indent}    "), depth + 1);
        let _ = writeln!(out, "{indent}}}");
    } else if ty == "bytes" {
        let _ = writeln!(out, "{indent}write_bytes(out, {expr});");
    } else {
        let _ = writeln!(out, "{indent}{expr}.serialize(out);");
    }
}

/// Writes the field-deserialization statements for one constructor, binding
/// each field under its field name.
fn read_body(out: &mut String, constructor: &Constructor, indent: &str) {
    for param in &constructor.params {
        if param.ty == "#" {
            let _ = writeln!(
                out,
                "{indent}let {}_value = reader.read_u32()?;",
                param.name
            );
            let _ = writeln!(out, "{indent}let _ = {}_value;", param.name);
            continue;
        }
        let field = binding_name(&param.name);
        if param.ty == "true" {
            let flags = param.flag_field.as_deref().unwrap_or("flags");
            let bit = param.flag_bit.unwrap_or(0);
            let _ = writeln!(
                out,
                "{indent}let {field} = {flags}_value & (1u32 << {bit}) != 0;"
            );
        } else if let Some(flags) = &param.flag_field {
            let bit = param.flag_bit.unwrap_or(0);
            let _ = writeln!(
                out,
                "{indent}let {field} = if {flags}_value & (1u32 << {bit}) != 0 {{"
            );
            let _ = writeln!(out, "{indent}    Some({})", read_value(&param.ty, 0));
            let _ = writeln!(out, "{indent}}} else {{");
            let _ = writeln!(out, "{indent}    None");
            let _ = writeln!(out, "{indent}}};");
        } else {
            let _ = writeln!(out, "{indent}let {field} = {};", read_value(&param.ty, 0));
        }
    }
}

/// An expression reading one value of TL type `ty` from `reader`.
fn read_value(ty: &str, depth: usize) -> String {
    if let Some(inner) = strip_vector(ty, "Vector") {
        let item = format!("item{depth}");
        format!(
            "{{ let id = reader.read_u32()?; if id != VECTOR_ID {{ return Err(Error::UnknownConstructor(id)); }} \
             let count = reader.read_u32()? as usize; let mut values = Vec::with_capacity(count.min(1024)); \
             for _ in 0..count {{ let before = reader.position(); let {item} = {}; \
             if reader.position() == before {{ return Err(Error::NonAdvancingElement); }} \
             values.push({item}); }} values }}",
            read_value(inner, depth + 1)
        )
    } else if let Some(inner) = strip_vector(ty, "vector") {
        let item = format!("item{depth}");
        format!(
            "{{ let count = reader.read_u32()? as usize; let mut values = Vec::with_capacity(count.min(1024)); \
             for _ in 0..count {{ let before = reader.position(); let {item} = {}; \
             if reader.position() == before {{ return Err(Error::NonAdvancingElement); }} \
             values.push({item}); }} values }}",
            read_value(inner, depth + 1)
        )
    } else if ty == "bytes" {
        "read_bytes(reader)?".to_owned()
    } else if is_enum_type(ty) {
        // Through Box's TlDeserialize so Reader depth accounting applies.
        format!("<Box<{}>>::deserialize(reader)?", enum_path(ty))
    } else {
        format!("<{}>::deserialize(reader)?", rust_type(ty))
    }
}

fn generate_tests(out: &mut String, types: &[&Constructor], functions: &[&Constructor]) {
    out.push_str("#[cfg(test)]\nmod roundtrip_tests {\n");
    out.push_str("    use super::*;\n\n");
    let mut by_result: BTreeMap<&str, Vec<&Constructor>> = BTreeMap::new();
    for constructor in types {
        by_result
            .entry(constructor.result.as_str())
            .or_default()
            .push(constructor);
    }
    for (result, variants) in &by_result {
        let path = enum_path(result);
        let test_name = format!("roundtrip_type_{}", snake(result));
        let _ = writeln!(out, "    #[test]");
        let _ = writeln!(out, "    fn {test_name}() {{");
        for variant in variants {
            let fields = sample_fields(variant, true);
            let value = if fields.is_empty() {
                format!("{path}::{}", variant_name(variant))
            } else {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|(field, value)| format!("{field}: {value}"))
                    .collect();
                format!(
                    "{path}::{} {{ {} }}",
                    variant_name(variant),
                    parts.join(", ")
                )
            };
            let _ = writeln!(out, "        let value = {value};");
            let _ = writeln!(
                out,
                "        assert_eq!(<{path}>::from_bytes(&value.to_bytes()).unwrap(), value);"
            );
        }
        let _ = writeln!(out, "    }}\n");
    }
    for function in functions {
        let path = function_path(function);
        let test_name = format!("roundtrip_function_{}", snake(&function.name));
        let generic = function.params.iter().any(|param| param.ty == "!X");
        let fields = sample_fields(function, true);
        let parts: Vec<String> = fields
            .iter()
            .map(|(field, value)| {
                if generic && field == "query" {
                    format!("{field}: {}::{}", enum_path("InputPeer"), "InputPeerSelf")
                } else {
                    format!("{field}: {value}")
                }
            })
            .collect();
        let _ = writeln!(out, "    #[test]");
        let _ = writeln!(out, "    fn {test_name}() {{");
        let _ = writeln!(
            out,
            "        let value = {path} {{ {} }};",
            parts.join(", ")
        );
        let deserialize_path = if generic {
            format!("{path}<{}>", enum_path("InputPeer"))
        } else {
            path.clone()
        };
        let _ = writeln!(
            out,
            "        assert_eq!(<{deserialize_path}>::from_bytes(&value.to_bytes()).unwrap(), value);"
        );
        if !generic {
            let _ = writeln!(
                out,
                "        assert_eq!(<{path} as TlFunction>::ID, {:#010x});",
                function.id
            );
        }
        let _ = writeln!(out, "    }}\n");
    }
    out.push_str("}\n");
}

/// Field names and Rust types for a constructor, skipping flag words.
fn field_list(constructor: &Constructor) -> Vec<(String, String)> {
    real_params(constructor)
        .iter()
        .map(|param| (field_name(&param.name), field_type(param)))
        .collect()
}

/// Sample (or default) field values for tests and `Default` impls.
fn sample_fields(constructor: &Constructor, sample: bool) -> Vec<(String, String)> {
    real_params(constructor)
        .iter()
        .map(|param| (field_name(&param.name), sample_value(param, sample)))
        .collect()
}

fn sample_value(param: &Param, sample: bool) -> String {
    if param.ty == "true" {
        return if sample { "true" } else { "false" }.to_owned();
    }
    if param.flag_field.is_some() {
        if sample {
            format!("Some({})", inner_sample(&param.ty, true))
        } else {
            "None".to_owned()
        }
    } else {
        inner_sample(&param.ty, sample)
    }
}

fn inner_sample(ty: &str, sample: bool) -> String {
    if let Some(inner) = strip_vector(ty, "Vector").or_else(|| strip_vector(ty, "vector")) {
        if sample {
            format!("vec![{}]", inner_sample(inner, true))
        } else {
            "Vec::new()".to_owned()
        }
    } else if ty == "bytes" {
        if sample {
            "vec![1u8, 2, 3]".to_owned()
        } else {
            "Vec::new()".to_owned()
        }
    } else if is_enum_type(ty) {
        "Box::new(Default::default())".to_owned()
    } else {
        match ty {
            "int" | "long" => if sample { "42" } else { "0" }.to_owned(),
            "double" => if sample { "1.5" } else { "0.0" }.to_owned(),
            "Bool" => if sample { "true" } else { "false" }.to_owned(),
            "string" => if sample {
                "\"mgngram\".to_owned()"
            } else {
                "String::new()"
            }
            .to_owned(),
            "int128" => "[7u8; 16]".to_owned(),
            "int256" => "[7u8; 32]".to_owned(),
            "Object" => "RawObject(vec![1, 0, 0, 0])".to_owned(),
            "!X" => "Default::default()".to_owned(),
            other => panic!("no sample value for TL type {other}"),
        }
    }
}

/// Picks a terminating variant per result type for the `Default` impl: one
/// whose required nested enums all terminate, preferring fewest fields.
fn default_variants<'a>(
    by_result: &BTreeMap<&'a str, Vec<&'a Constructor>>,
) -> HashMap<&'a str, &'a Constructor> {
    let mut terminating: HashSet<&str> = HashSet::new();
    loop {
        let mut changed = false;
        for (result, variants) in by_result {
            if terminating.contains(result) {
                continue;
            }
            let ok = variants.iter().any(|variant| {
                real_params(variant).iter().all(|param| {
                    param.flag_field.is_some()
                        || !is_enum_type(&param.ty)
                        || terminating.contains(param.ty.as_str())
                })
            });
            if ok {
                terminating.insert(result);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut defaults = HashMap::new();
    for (result, variants) in by_result {
        assert!(
            terminating.contains(result),
            "TL type {result} has no terminating variant for Default"
        );
        let best = variants
            .iter()
            .filter(|variant| {
                real_params(variant).iter().all(|param| {
                    param.flag_field.is_some()
                        || !is_enum_type(&param.ty)
                        || terminating.contains(param.ty.as_str())
                })
            })
            .min_by_key(|variant| real_params(variant).len())
            .expect("terminating variant exists");
        defaults.insert(*result, *best);
    }
    defaults
}

fn real_params(constructor: &Constructor) -> Vec<&Param> {
    constructor
        .params
        .iter()
        .filter(|param| param.ty != "#")
        .collect()
}

fn flag_fields(constructor: &Constructor) -> Vec<String> {
    constructor
        .params
        .iter()
        .filter(|param| param.ty == "#")
        .map(|param| param.name.clone())
        .collect()
}

fn field_type(param: &Param) -> String {
    if param.ty == "true" {
        return "bool".to_owned();
    }
    let inner = inner_type(&param.ty);
    if param.flag_field.is_some() {
        format!("Option<{inner}>")
    } else {
        inner
    }
}

fn inner_type(ty: &str) -> String {
    if let Some(inner) = strip_vector(ty, "Vector").or_else(|| strip_vector(ty, "vector")) {
        format!("Vec<{}>", inner_type(inner))
    } else if ty == "bytes" {
        "Vec<u8>".to_owned()
    } else if is_enum_type(ty) {
        format!("Box<{}>", enum_path(ty))
    } else {
        rust_type(ty)
    }
}

fn response_type(result: &str) -> String {
    if let Some(inner) = strip_vector(result, "Vector").or_else(|| strip_vector(result, "vector")) {
        if is_enum_type(inner) {
            format!("Vec<{}>", enum_path(inner))
        } else {
            format!("Vec<{}>", inner_type(inner))
        }
    } else if result == "bytes" {
        "Vec<u8>".to_owned()
    } else if is_enum_type(result) {
        enum_path(result)
    } else {
        rust_type(result)
    }
}

fn rust_type(ty: &str) -> String {
    match ty {
        "int" => "i32",
        "long" => "i64",
        "double" => "f64",
        "string" => "String",
        "Bool" => "bool",
        "int128" => "[u8; 16]",
        "int256" => "[u8; 32]",
        "Object" => "RawObject",
        "!X" => "Q",
        other => panic!("no Rust type mapping for TL type {other}"),
    }
    .to_owned()
}

fn is_enum_type(ty: &str) -> bool {
    !matches!(
        ty,
        "int"
            | "long"
            | "double"
            | "string"
            | "Bool"
            | "true"
            | "bytes"
            | "int128"
            | "int256"
            | "Object"
            | "!X"
            | "#"
    ) && strip_vector(ty, "Vector").is_none()
        && strip_vector(ty, "vector").is_none()
}

fn strip_vector<'a>(ty: &'a str, kind: &str) -> Option<&'a str> {
    ty.strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix('<'))
        .and_then(|rest| rest.strip_suffix('>'))
}

fn namespace_of(name: &str) -> Option<&str> {
    name.split_once('.').map(|(namespace, _)| namespace)
}

fn local_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn enum_path(result: &str) -> String {
    match namespace_of(result) {
        Some(namespace) => format!(
            "crate::generated::types::{namespace}::{}",
            pascal(local_name(result))
        ),
        None => format!("crate::generated::types::{}", pascal(local_name(result))),
    }
}

fn function_path(function: &Constructor) -> String {
    match namespace_of(&function.name) {
        Some(namespace) => format!(
            "crate::generated::functions::{namespace}::{}",
            pascal(local_name(&function.name))
        ),
        None => format!(
            "crate::generated::functions::{}",
            pascal(local_name(&function.name))
        ),
    }
}

fn variant_name(constructor: &Constructor) -> String {
    pascal(local_name(&constructor.name))
}

fn pascal(name: &str) -> String {
    name.split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch == '.' {
            out.push('_');
        } else if ch.is_uppercase() {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn field_name(name: &str) -> String {
    match name {
        "self" => "self_".to_owned(),
        "type" | "final" | "loop" | "static" | "ref" | "box" | "move" | "match" | "where"
        | "async" | "await" | "dyn" | "try" | "const" | "enum" | "struct" | "trait" | "impl"
        | "fn" | "let" | "mut" | "pub" | "use" | "mod" | "in" | "for" | "if" | "else"
        | "return" | "break" | "continue" => format!("r#{name}"),
        _ => name.to_owned(),
    }
}

fn binding_name(name: &str) -> String {
    format!("field_{name}")
}
