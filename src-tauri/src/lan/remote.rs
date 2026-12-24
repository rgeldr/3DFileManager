pub const HOST_ONLY_MESSAGE: &str =
    "That action stays on the host PC. Connect there to delete, rename, move, rescan, or change the library folder.";

pub const REMOTE_RENAME_MESSAGE: &str =
    "Rename and move stay on the host PC.";

pub fn remote_update_allowed(
    current_sort: &str,
    new_sort: &str,
    current_folder: Option<i64>,
    new_folder: Option<i64>,
) -> bool {
    current_sort == new_sort && current_folder == new_folder
}