// SPDX-License-Identifier: MIT

//! Core value inspection functionality.

use crate::value_repr::{truncate_chars, ValueRepr};
use ocaml_sys::{
    field as field_val, is_block, is_long, tag_val, wosize_val, Value as RawOCaml, CLOSURE, DOUBLE,
    DOUBLE_ARRAY, INFIX, NO_SCAN, STRING,
};
use std::fmt;

/// Maximum depth for recursive inspection to avoid infinite loops
const MAX_DEPTH: usize = 8;

/// Maximum number of fields to display for blocks to keep output readable
const MAX_FIELDS_DISPLAY: usize = 10;

/// A value inspector that can analyze and display OCaml runtime values.
#[derive(Clone)]
pub struct ValueInspector {
    repr: ValueRepr,
}

impl ValueInspector {
    /// Inspect a raw OCaml value and create a new inspector.
    ///
    /// This function analyzes the given raw OCaml value and creates a
    /// representation that shows its internal structure.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `RawOCaml` value is valid and points
    /// to a properly initialized OCaml value.
    pub unsafe fn inspect(raw: RawOCaml) -> Self {
        let repr = Self::inspect_value_recursive(raw, &mut Vec::new());
        ValueInspector { repr }
    }

    /// Get the value representation.
    pub fn repr(&self) -> &ValueRepr {
        &self.repr
    }

    /// Get a compact single-line representation of the value.
    pub fn compact(&self) -> String {
        Self::compact_repr(&self.repr, 0)
    }

    /// Recursively inspect an OCaml value. `parents` has the blocks that contain it.
    unsafe fn inspect_value_recursive(raw: RawOCaml, parents: &mut Vec<RawOCaml>) -> ValueRepr {
        if let Some(levels) = parents.iter().rev().position(|parent| *parent == raw) {
            return ValueRepr::Error {
                message: format!(
                    "Cyclic value, this is the block that is {} level(s) above",
                    levels + 1
                ),
            };
        }
        if parents.len() > MAX_DEPTH {
            return ValueRepr::Error {
                message: format!("Maximum inspection depth ({}) exceeded", MAX_DEPTH),
            };
        }

        if is_long(raw) {
            // Immediate value
            Self::inspect_immediate(raw)
        } else if is_block(raw) {
            // Block value
            Self::inspect_block(raw, parents)
        } else {
            ValueRepr::Error {
                message: "Invalid OCaml value: neither immediate nor block".to_string(),
            }
        }
    }

    /// Inspect an immediate (non-block) value.
    unsafe fn inspect_immediate(raw: RawOCaml) -> ValueRepr {
        let value: isize = raw;

        // OCaml integers are represented as (value << 1) | 1
        let interpretation = if value & 1 == 1 {
            // This is a tagged integer
            let int_val = value >> 1;

            // Special handling for known OCaml constants
            if raw == ocaml_sys::TRUE {
                format!("integer {} (likely boolean true)", int_val)
            } else if raw == 0x1 {
                // UNIT, FALSE, NONE, EMPTY_LIST all have value 0x1
                // These all decode to integer 0, so we list all possibilities
                "integer 0 (could be: unit, boolean false, empty list, None)".to_string()
            } else {
                format!("integer {}", int_val)
            }
        } else {
            // This should not happen for immediate values in practice
            format!("raw immediate value {:#x}", value)
        };

        ValueRepr::Immediate {
            value,
            interpretation,
        }
    }

    /// Inspect a block value.
    unsafe fn inspect_block(raw: RawOCaml, parents: &mut Vec<RawOCaml>) -> ValueRepr {
        let tag = tag_val(raw);
        let size = wosize_val(raw);

        match tag {
            // String tag
            t if t == STRING => Self::inspect_string(raw),

            // Double array tag (float array)
            t if t == DOUBLE_ARRAY => Self::inspect_float_array(raw),

            // Closure tag, and the one for each of the other functions that share a closure
            t if t == CLOSURE || t == INFIX => ValueRepr::Custom {
                tag,
                size,
                description: "function closure".to_string(),
            },

            // Double tag (boxed float)
            t if t == DOUBLE => ValueRepr::Float {
                value: *(raw as *const f64),
            },

            // Custom blocks (for custom C types, bigarrays, etc.)
            t if t >= NO_SCAN => ValueRepr::Custom {
                tag,
                size,
                description: Self::describe_custom_block(tag),
            },

            // Regular block (variant, tuple, record, etc.)
            _ => Self::inspect_regular_block(raw, tag, size, parents),
        }
    }

    /// Inspect a string value.
    unsafe fn inspect_string(raw: RawOCaml) -> ValueRepr {
        // The header has the size in words, and the last byte of the block has the number of
        // unused bytes before it
        const WORD_SIZE: usize = std::mem::size_of::<RawOCaml>();
        let block_size = wosize_val(raw) * WORD_SIZE;
        if block_size == 0 {
            return ValueRepr::Error {
                message: "Invalid string: the block is empty".to_string(),
            };
        }
        let unused_bytes = *(raw as *const u8).add(block_size - 1) as usize;
        if unused_bytes >= WORD_SIZE {
            return ValueRepr::Error {
                message: format!("Invalid string: the last byte of the block is {unused_bytes}"),
            };
        }
        let byte_length = block_size - 1 - unused_bytes;

        let bytes = std::slice::from_raw_parts(raw as *const u8, byte_length);

        ValueRepr::String {
            content: String::from_utf8_lossy(bytes).into_owned(),
            byte_length,
        }
    }

    /// Inspect a float array, or a record in which all the fields are floats.
    unsafe fn inspect_float_array(raw: RawOCaml) -> ValueRepr {
        // The elements are not values, they are stored directly in the block
        let size = wosize_val(raw) * std::mem::size_of::<RawOCaml>() / std::mem::size_of::<f64>();
        let fields = Self::inspect_fields(size, |i| ValueRepr::Float {
            value: *(raw as *const f64).add(i),
        });

        ValueRepr::Block {
            tag: DOUBLE_ARRAY,
            size,
            fields,
            interpretation: format!("float array or record of {} floats", size),
        }
    }

    /// Inspect the first fields of a block, to avoid excessive output.
    fn inspect_fields(
        size: usize,
        inspect_field: impl FnMut(usize) -> ValueRepr,
    ) -> Vec<ValueRepr> {
        let mut fields: Vec<_> = (0..size.min(MAX_FIELDS_DISPLAY))
            .map(inspect_field)
            .collect();

        // If we truncated fields, add a note
        if size > MAX_FIELDS_DISPLAY {
            fields.push(ValueRepr::Error {
                message: format!("... and {} more fields", size - MAX_FIELDS_DISPLAY),
            });
        }
        fields
    }

    /// Inspect a regular block (variant, tuple, record, etc.).
    unsafe fn inspect_regular_block(
        raw: RawOCaml,
        tag: u8,
        size: usize,
        parents: &mut Vec<RawOCaml>,
    ) -> ValueRepr {
        let interpretation = Self::interpret_block_type(tag, size);

        parents.push(raw);
        let fields = Self::inspect_fields(size, |i| {
            let field_raw = *(field_val(raw, i) as *const RawOCaml);
            Self::inspect_value_recursive(field_raw, parents)
        });
        parents.pop();

        ValueRepr::Block {
            tag,
            size,
            fields,
            interpretation,
        }
    }

    /// Interpret the type of a block based on its tag and size.
    fn interpret_block_type(tag: u8, size: usize) -> String {
        match tag {
            0 => match size {
                0 => "variant constructor or unit tuple".to_string(),
                1 => "option Some or single-field record".to_string(),
                2 => "list cons cell (::), pair tuple or record".to_string(),
                n => format!("tuple/record with {} fields", n),
            },
            1..=255 => format!("variant constructor with tag {}", tag),
        }
    }

    /// Describe a custom block based on its tag.
    fn describe_custom_block(tag: u8) -> String {
        match tag {
            t if t == NO_SCAN => "abstract/custom block".to_string(),
            255 => "bigarray or similar".to_string(),
            _ => format!("custom block (tag {})", tag),
        }
    }

    /// Create a compact representation that fits on one line.
    fn compact_repr(repr: &ValueRepr, depth: usize) -> String {
        const MAX_COMPACT_DEPTH: usize = 3;

        if depth > MAX_COMPACT_DEPTH {
            return "...".to_string();
        }

        match repr {
            ValueRepr::Immediate { interpretation, .. } => interpretation.clone(),
            ValueRepr::String {
                content,
                byte_length,
            } => match truncate_chars(content, 20) {
                Some(start) => format!("{:?} ({} bytes)", format!("{start}..."), byte_length),
                None => format!("{:?}", content),
            },
            ValueRepr::Block {
                tag,
                size,
                fields,
                interpretation,
            } => {
                if fields.is_empty() {
                    format!("{} (tag={}, size={})", interpretation, tag, size)
                } else if fields.len() == 1 {
                    format!(
                        "{} [{}]",
                        interpretation,
                        Self::compact_repr(&fields[0], depth + 1)
                    )
                } else {
                    let field_reprs: Vec<String> = fields
                        .iter()
                        .take(3)
                        .map(|f| Self::compact_repr(f, depth + 1))
                        .collect();
                    let fields_str = if fields.len() > 3 {
                        format!("{}, ...", field_reprs.join(", "))
                    } else {
                        field_reprs.join(", ")
                    };
                    format!("{} [{}]", interpretation, fields_str)
                }
            }
            ValueRepr::Float { value } => format!("{:?}", value),
            ValueRepr::Custom {
                description,
                tag,
                size,
            } => {
                format!("{} (tag={}, size={})", description, tag, size)
            }
            ValueRepr::Error { message } => {
                format!("Error: {}", message)
            }
        }
    }
}

impl fmt::Display for ValueInspector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.repr)
    }
}

impl fmt::Debug for ValueInspector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValueInspector")
            .field("repr", &self.repr)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_immediate_value_interpretation() {
        // Test OCaml integer encoding
        // OCaml integers are encoded as (value << 1) | 1
        let ocaml_int_5 = (5 << 1) | 1; // Should be 11 in binary

        unsafe {
            let inspector = ValueInspector::inspect(ocaml_int_5 as RawOCaml);
            match inspector.repr() {
                ValueRepr::Immediate {
                    value,
                    interpretation,
                } => {
                    assert_eq!(*value, ocaml_int_5 as isize);
                    assert!(interpretation.contains("integer 5"));
                }
                _ => panic!("Expected immediate value"),
            }
        }
    }

    #[test]
    fn test_unit_value() {
        unsafe {
            let inspector = ValueInspector::inspect(ocaml_sys::UNIT);
            match inspector.repr() {
                ValueRepr::Immediate { interpretation, .. } => {
                    // Unit is one of the possibilities for 0x1
                    assert!(interpretation.contains("unit"));
                }
                _ => panic!("Expected immediate value for unit"),
            }
        }
    }

    #[test]
    fn test_boolean_values() {
        unsafe {
            let true_inspector = ValueInspector::inspect(ocaml_sys::TRUE);
            match true_inspector.repr() {
                ValueRepr::Immediate { interpretation, .. } => {
                    assert!(interpretation.contains("true"));
                }
                _ => panic!("Expected immediate value for true"),
            }

            let false_inspector = ValueInspector::inspect(ocaml_sys::FALSE);
            match false_inspector.repr() {
                ValueRepr::Immediate { interpretation, .. } => {
                    // False is one of the possibilities for 0x1
                    assert!(interpretation.contains("false"));
                }
                _ => panic!("Expected immediate value for false"),
            }
        }
    }

    #[test]
    fn test_compact_representation() {
        unsafe {
            let inspector = ValueInspector::inspect((42 << 1) | 1);
            let compact = inspector.compact();
            assert!(compact.contains("42"));
            assert!(!compact.contains('\n')); // Should be single line
        }
    }

    #[test]
    fn test_truncation_of_multibyte_strings() {
        let inspect_str = |content: String| ValueInspector {
            repr: ValueRepr::String {
                byte_length: content.len(),
                content,
            },
        };

        // The byte limits are in the middle of the last characters
        let compact = inspect_str("a".repeat(19) + "ééé").compact();
        assert_eq!(compact, format!("\"{}é...\" (25 bytes)", "a".repeat(19)));

        let display = inspect_str("a".repeat(49) + "ééé").to_string();
        assert!(display.contains(&format!("\"{}é...\"", "a".repeat(49))));

        // Not truncated, even if there are more than 20 bytes
        assert_eq!(
            inspect_str("é".repeat(20)).compact(),
            format!("\"{}\"", "é".repeat(20))
        );
    }

    /// A block with a header followed by the contents, like OCaml has them in memory.
    fn block(tag: u8, contents: &[u64]) -> Vec<u64> {
        let mut block = vec![((contents.len() as u64) << 10) | tag as u64];
        block.extend_from_slice(contents);
        block
    }

    fn raw_value(block: &[u64]) -> RawOCaml {
        block[1..].as_ptr() as RawOCaml
    }

    fn inspect_block(tag: u8, contents: &[u64]) -> ValueRepr {
        let block = block(tag, contents);
        unsafe { ValueInspector::inspect(raw_value(&block)) }.repr
    }

    fn fields(repr: ValueRepr) -> Vec<ValueRepr> {
        match repr {
            ValueRepr::Block { fields, .. } => fields,
            repr => panic!("unexpected representation: {repr:?}"),
        }
    }

    #[test]
    fn test_string_contents() {
        // The last byte tells how much padding there is before it
        for (expected, contents) in [
            ("", vec![u64::from_ne_bytes(*b"\0\0\0\0\0\0\0\x07")]),
            ("abc", vec![u64::from_ne_bytes(*b"abc\0\0\0\0\x04")]),
            ("a\0\ncdef", vec![u64::from_ne_bytes(*b"a\0\ncdef\0")]),
            (
                "aaaaaaaa",
                vec![
                    0x6161616161616161,
                    u64::from_ne_bytes(*b"\0\0\0\0\0\0\0\x07"),
                ],
            ),
        ] {
            let expected = ValueRepr::String {
                content: expected.to_string(),
                byte_length: expected.len(),
            };
            assert_eq!(inspect_block(STRING, &contents), expected);
        }

        for contents in [vec![], vec![u64::from_ne_bytes(*b"abc\0\0\0\0\x08")]] {
            let corrupted = inspect_block(STRING, &contents);
            assert_eq!(corrupted.type_name(), "error", "{corrupted}");
        }

        let invalid = inspect_block(STRING, &[u64::from_ne_bytes(*b"a\xffb\0\0\0\0\x04")]);
        assert_eq!(invalid.to_string(), "String(3 bytes): \"a\u{fffd}b\"");

        // The compact representation is always a single line
        let block = block(STRING, &[u64::from_ne_bytes(*b"a\nb\0\0\0\0\x04")]);
        let compact = unsafe { ValueInspector::inspect(raw_value(&block)) }.compact();
        assert_eq!(compact, r#""a\nb""#);
    }

    #[test]
    fn test_floats() {
        let float = |value| ValueRepr::Float { value };

        assert_eq!(inspect_block(DOUBLE, &[1.5f64.to_bits()]), float(1.5));

        let two_floats = inspect_block(DOUBLE_ARRAY, &[1.5f64.to_bits(), (-2.0f64).to_bits()]);
        assert_eq!(fields(two_floats), [float(1.5), float(-2.0)]);

        let many_floats = fields(inspect_block(DOUBLE_ARRAY, &[0; 12]));
        assert_eq!(many_floats.len(), MAX_FIELDS_DISPLAY + 1);
        assert_eq!(
            many_floats[MAX_FIELDS_DISPLAY].to_string(),
            "Error: ... and 2 more fields"
        );
    }

    #[test]
    fn test_cyclic_values() {
        // let rec x = [ 1; 2 ] @ x
        let mut second = block(0, &[5, 0]);
        let first = block(0, &[3, raw_value(&second) as u64]);
        second[2] = raw_value(&first) as u64;

        let repr = unsafe { ValueInspector::inspect(raw_value(&first)) }.repr;
        let second_repr = fields(repr).remove(1);
        let cycle = fields(second_repr).remove(1);
        assert!(cycle.to_string().contains("2 level(s) above"), "{cycle}");

        // The same block more than once is not a cycle
        let shared = block(0, &[3]);
        let pair = inspect_block(0, &[raw_value(&shared) as u64; 2]);
        assert!(!pair.to_string().contains("Cyclic"), "{pair}");
    }

    #[test]
    fn test_blocks_that_are_not_scanned() {
        // The contents are code pointers, that must not be read as values
        match inspect_block(INFIX, &[0x1000, 0x2000]) {
            ValueRepr::Custom { description, .. } => assert_eq!(description, "function closure"),
            repr => panic!("unexpected representation: {repr:?}"),
        }
    }
}
