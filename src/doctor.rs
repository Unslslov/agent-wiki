use std::process::Command;

pub fn run(editor: &str, json: bool) -> Result<u8, String> {
    let win_node = "/mnt/c/Program Files/nodejs/node.exe";
    let windows = cfg!(target_os = "linux") && std::path::Path::new(win_node).is_file();
    let mut cmd = Command::new(if windows { win_node } else { "node" });
    let dir = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut cwd = dir.to_string_lossy().to_string();
    if windows {
        if let Some(rest) = cwd.strip_prefix("/mnt/") {
            if let Some((drive, tail)) = rest.split_once('/') {
                if drive.len() == 1 {
                    cwd = format!("{drive}:/{tail}");
                }
            }
        }
    }
    let script = concat!(
        include_str!("../hooks/wiki-doctor.cjs"),
        "\nmain(process.argv.slice(1)).catch(e=>{console.error(e.message);process.exitCode=2});"
    );
    let status = cmd.arg("-e").arg(script).arg(editor)
        .arg(if json { "--json" } else { "--text" }).arg(cwd)
        .status().map_err(|e| format!("Cannot start Node.js for wiki doctor: {e}"))?;
    Ok(status.code().unwrap_or(2) as u8)
}
