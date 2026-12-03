//! Moving files to the system's trash, from which they can be taken back.
use std::path::Path;
use std::sync::Arc;

/// Puts a file or a folder aside; the error is shown to the user.
pub type Trash = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

fn move_to_trash(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut context = trash::TrashContext::new();
        // Asking the Finder would need an authorisation and play its sound.
        context.set_delete_method(DeleteMethod::NsFileManager);
        context.delete(path)
    };
    #[cfg(not(target_os = "macos"))]
    let result = trash::delete(path);
    result.map_err(|e| e.to_string())
}

/// The trash of the system.
pub fn system() -> Trash {
    Arc::new(move_to_trash)
}
