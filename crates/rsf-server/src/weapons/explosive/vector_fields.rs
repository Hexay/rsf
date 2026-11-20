//! An explosive's non-saved fields by vanilla name (`watch::Field`, crate::vector).

use super::Explosive;

crate::part_fields!(Explosive {
    "creatorEntity" => |x| x.creator;
});
