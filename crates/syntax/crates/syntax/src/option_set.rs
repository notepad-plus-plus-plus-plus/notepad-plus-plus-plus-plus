//! Lexer option metadata and application.
//!
//! Port of Lexilla's `OptionSet.h`/`OptionSet.cxx`. The Rust port replaces
//! the C++ member-pointer binding with closures over the lexer's options
//! struct; names, types, descriptions, change reporting, and the property
//! name list format are identical. Values are kept as raw bytes like the
//! reference `const char *` strings.

use crate::alloc_compat::*;
use crate::constants::{SC_TYPE_BOOLEAN, SC_TYPE_INTEGER, SC_TYPE_STRING};
use crate::prop_set::atoi;

/// Whether the new value differs from the current boolean (`SetOptionValue`).
#[must_use]
pub fn set_option_value_bool(current: &mut bool, val: &[u8]) -> bool {
    let option = atoi(val) != 0;
    if *current != option {
        *current = option;
        true
    } else {
        false
    }
}

/// Whether the new value differs from the current integer (`SetOptionValue`).
#[must_use]
pub fn set_option_value_int(current: &mut i32, val: &[u8]) -> bool {
    let option = atoi(val);
    if *current != option {
        *current = option;
        true
    } else {
        false
    }
}

/// Whether the new value differs from the current string value
/// (`SetOptionValue`).
#[must_use]
pub fn set_option_value_bytes(current: &mut Vec<u8>, val: &[u8]) -> bool {
    if current != val {
        *current = val.to_vec();
        true
    } else {
        false
    }
}

/// Property kind as reported by `PropertyType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyKind {
    /// `SC_TYPE_BOOLEAN`.
    Bool,
    /// `SC_TYPE_INTEGER`.
    Int,
    /// `SC_TYPE_STRING`.
    Str,
}

impl PropertyKind {
    fn to_sc_type(self) -> i32 {
        match self {
            Self::Bool => SC_TYPE_BOOLEAN,
            Self::Int => SC_TYPE_INTEGER,
            Self::Str => SC_TYPE_STRING,
        }
    }
}

/// Apply closure type: writes the parsed value into the lexer's options.
pub type OptionApply<Options> = Box<dyn Fn(&mut Options, &[u8]) -> bool + Send>;

/// Definition of one named option: metadata plus an apply closure over the
/// owning lexer's options.
pub struct PropertyDefinition<Options> {
    name: &'static str,
    kind: PropertyKind,
    description: &'static str,
    /// Stored textual value as returned by `PropertyGet` (the reference keeps
    /// the raw string independent of parse success).
    value: Vec<u8>,
    apply: OptionApply<Options>,
}

/// Descriptive information about an options struct for a lexer.
///
/// Holds the names, types, and descriptions of boolean, integer and string
/// options and allows setting options and retrieving metadata about them.
pub struct OptionSet<Options> {
    name_to_def: Vec<PropertyDefinition<Options>>,
    names: String,
    word_lists: String,
}

impl<Options> Default for OptionSet<Options> {
    fn default() -> Self {
        Self {
            name_to_def: Vec::new(),
            names: String::new(),
            word_lists: String::new(),
        }
    }
}

impl<Options> OptionSet<Options> {
    /// Create an empty option set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn append_name(&mut self, name: &str) {
        if !self.names.is_empty() {
            self.names += "\n";
        }
        self.names += name;
    }

    /// Define a boolean property.
    pub fn define_property_bool(
        &mut self,
        name: &'static str,
        apply: impl Fn(&mut Options, &[u8]) -> bool + Send + 'static,
        description: &'static str,
    ) {
        self.name_to_def.push(PropertyDefinition {
            name,
            kind: PropertyKind::Bool,
            description,
            value: Vec::new(),
            apply: Box::new(apply),
        });
        self.append_name(name);
    }

    /// Define an integer property.
    pub fn define_property_int(
        &mut self,
        name: &'static str,
        apply: impl Fn(&mut Options, &[u8]) -> bool + Send + 'static,
        description: &'static str,
    ) {
        self.name_to_def.push(PropertyDefinition {
            name,
            kind: PropertyKind::Int,
            description,
            value: Vec::new(),
            apply: Box::new(apply),
        });
        self.append_name(name);
    }

    /// Define a string property.
    pub fn define_property_string(
        &mut self,
        name: &'static str,
        apply: impl Fn(&mut Options, &[u8]) -> bool + Send + 'static,
        description: &'static str,
    ) {
        self.name_to_def.push(PropertyDefinition {
            name,
            kind: PropertyKind::Str,
            description,
            value: Vec::new(),
            apply: Box::new(apply),
        });
        self.append_name(name);
    }

    /// The `\n`-joined property names in definition order (`PropertyNames`).
    #[must_use]
    pub fn property_names(&self) -> &str {
        &self.names
    }

    /// Type of a property, or boolean when the name is unknown (`PropertyType`).
    #[must_use]
    pub fn property_type(&self, name: &str) -> i32 {
        self.name_to_def
            .iter()
            .find(|def| def.name == name)
            .map_or(SC_TYPE_BOOLEAN, |def| def.kind.to_sc_type())
    }

    /// Description of a property, or empty when unknown (`DescribeProperty`).
    #[must_use]
    pub fn describe_property(&self, name: &str) -> &str {
        self.name_to_def
            .iter()
            .find(|def| def.name == name)
            .map_or("", |def| def.description)
    }

    /// Apply `val` to the option `name` on `base`, reporting whether the
    /// option value changed (`PropertySet`).
    pub fn property_set(&mut self, base: &mut Options, name: &str, val: &[u8]) -> bool {
        if let Some(def) = self.name_to_def.iter_mut().find(|def| def.name == name) {
            let changed = (def.apply)(base, val);
            def.value = val.to_vec();
            changed
        } else {
            false
        }
    }

    /// The last value set for `name`, or `None` when unknown (`PropertyGet`).
    #[must_use]
    pub fn property_get(&self, name: &str) -> Option<&[u8]> {
        self.name_to_def
            .iter()
            .find(|def| def.name == name)
            .map(|def| def.value.as_slice())
    }

    /// Record the word list descriptions (`DefineWordListSets`).
    pub fn define_word_list_sets(&mut self, word_list_descriptions: &[&str]) {
        self.word_lists = join_word_list_descriptions(word_list_descriptions);
    }

    /// The `\n`-joined word list descriptions (`DescribeWordListSets`).
    #[must_use]
    pub fn describe_word_list_sets(&self) -> &str {
        &self.word_lists
    }
}

/// Join word list descriptions with newlines (`JoinWordListDescriptions`).
#[must_use]
pub fn join_word_list_descriptions(word_list_descriptions: &[&str]) -> String {
    word_list_descriptions.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Simple example options structure with each type: string, bool, int
    #[derive(Default)]
    struct Options {
        so: Vec<u8>,
        bo: bool,
        io: i32,
    }

    const DENSE_WORD_LISTS: [&str; 4] = ["Keywords 1", "Keywords 2", "Keywords 3", "Keywords 4"];
    const SPARSE_WORD_LISTS: [&str; 5] = ["", "", "Keywords 1", "", "Keywords 2"];

    fn make_set() -> OptionSet<Options> {
        let mut os = OptionSet::new();
        os.define_property_string(
            "string.option",
            |o: &mut Options, v| set_option_value_bytes(&mut o.so, v),
            "StringOption",
        );
        os.define_property_bool(
            "bool.option",
            |o, v| set_option_value_bool(&mut o.bo, v),
            "BoolOption",
        );
        os.define_property_int(
            "int.option",
            |o, v| set_option_value_int(&mut o.io, v),
            "IntOption",
        );
        os
    }

    #[test]
    fn is_empty_initially() {
        let os = OptionSet::<Options>::new();
        assert_eq!(os.property_names(), "");
    }

    #[test]
    fn missing_option() {
        let mut os = OptionSet::<Options>::new();
        let mut options = Options::default();
        assert!(os.property_get("missing").is_none());
        assert_eq!(os.property_type("missing"), SC_TYPE_BOOLEAN);
        assert!(!os.property_set(&mut options, "missing", b"1"));
    }

    #[test]
    fn define() {
        let os = make_set();
        assert_eq!(os.property_get("string.option"), Some(&b""[..]));
        assert_eq!(os.property_type("string.option"), SC_TYPE_STRING);
        assert_eq!(os.describe_property("string.option"), "StringOption");

        assert_eq!(os.property_get("bool.option"), Some(&b""[..]));
        assert_eq!(os.property_type("bool.option"), SC_TYPE_BOOLEAN);
        assert_eq!(os.describe_property("bool.option"), "BoolOption");

        assert_eq!(os.property_get("int.option"), Some(&b""[..]));
        assert_eq!(os.property_type("int.option"), SC_TYPE_INTEGER);
        assert_eq!(os.describe_property("int.option"), "IntOption");

        // This is really a set and could be reordered but is currently in definition order
        assert_eq!(
            os.property_names(),
            "string.option\nbool.option\nint.option"
        );
    }

    #[test]
    fn set() {
        let mut os = make_set();
        let mut options = Options::default();

        assert_eq!(os.property_get("string.option"), Some(&b""[..]));
        assert!(os.property_set(&mut options, "string.option", b"string"));
        assert_eq!(os.property_get("string.option"), Some(&b"string"[..]));
        // Setting to same as before returns false
        assert!(!os.property_set(&mut options, "string.option", b"string"));
        assert!(os.property_set(&mut options, "string.option", b"anotherString"));
        assert_eq!(
            os.property_get("string.option"),
            Some(&b"anotherString"[..])
        );

        assert!(os.property_set(&mut options, "bool.option", b"1"));
        assert_eq!(os.property_get("bool.option"), Some(&b"1"[..]));
        assert!(!os.property_set(&mut options, "bool.option", b"1"));
        assert!(os.property_set(&mut options, "bool.option", b"0"));

        assert!(os.property_set(&mut options, "int.option", b"2"));
        assert_eq!(os.property_get("int.option"), Some(&b"2"[..]));
        assert!(!os.property_set(&mut options, "int.option", b"2"));
        assert!(os.property_set(&mut options, "int.option", b"3"));
    }

    #[test]
    fn word_list_sets() {
        let mut os = OptionSet::<Options>::new();
        assert_eq!(os.describe_word_list_sets(), "");
        os.define_word_list_sets(&DENSE_WORD_LISTS);
        assert_eq!(
            os.describe_word_list_sets(),
            "Keywords 1\nKeywords 2\nKeywords 3\nKeywords 4"
        );

        let mut os2 = OptionSet::<Options>::new();
        assert_eq!(os2.describe_word_list_sets(), "");
        os2.define_word_list_sets(&SPARSE_WORD_LISTS);
        assert_eq!(
            os2.describe_word_list_sets(),
            "\n\nKeywords 1\n\nKeywords 2"
        );
    }
}
