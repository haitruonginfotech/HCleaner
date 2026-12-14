//! Opening the file manager on an entry. The path always comes from backend state,
//! never from the frontend.

use std::path::Path;
use std::process::Command;

/// Shows `path` selected in the system file manager (Explorer on Windows).
pub fn reveal_in_file_manager(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Windows paths cannot contain `"`, so quoting the path cannot be broken out of.
        let arg = format!("/select,\"{}\"", path.display());
        Command::new("explorer.exe").raw_arg(arg).spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg("-R").arg(path).spawn()?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let target = path.parent().unwrap_or(path);
        Command::new("xdg-open").arg(target).spawn()?;
        Ok(())
    }
}
