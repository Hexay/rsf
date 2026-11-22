//! `BaseScriptableObject` identity: assets compare by `FilenameStringId` (BaseScriptableObject.cs).
//! Breadth pass: unwired; `None` is a null reference.

/// A `BaseScriptableObject` reference: its `FilenameStringId` (StringPool id of the asset path).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScriptableRef {
    pub filename_string_id: u32,
}

/// port: BaseScriptableObject.op_Equality — both null are equal; one null is not.
#[crate::probe::hit]
pub fn op_equality(a: Option<&ScriptableRef>, b: Option<&ScriptableRef>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::eq(a, b) || a.filename_string_id == b.filename_string_id,
        (None, None) => true,
        _ => false,
    }
}

/// port: BaseScriptableObject.op_Inequality
#[crate::probe::hit]
pub fn op_inequality(a: Option<&ScriptableRef>, b: Option<&ScriptableRef>) -> bool {
    !op_equality(a, b)
}

/// port: BaseScriptableObject.Equals — `o` must be a `BaseScriptableObject` (`None` otherwise).
#[crate::probe::hit]
pub fn equals(this: &ScriptableRef, o: Option<&ScriptableRef>) -> bool {
    o.is_some_and(|o| op_equality(Some(o), Some(this)))
}

/// port: BaseScriptableObject.GetHashCode
#[crate::probe::hit]
pub fn get_hash_code(this: &ScriptableRef) -> i32 {
    this.filename_string_id as i32
}
