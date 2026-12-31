// One OS credential per exact endpoint. Never pass the key on a command line.
use std::io;
#[cfg(not(windows))]
pub fn credential(base: &str, value: Option<&str>) -> io::Result<String> {
    use std::{io::Write, process::Stdio};
    let mut cmd = crate::background_command("secret-tool");
    match value {
        None => cmd.arg("lookup"),
        Some("") => cmd.arg("clear"),
        Some(_) => cmd.args(["store", "--label=Yava Dota coach"]),
    };
    let mut child = cmd
        .args(["application", "yava-dota", "endpoint", base])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(key) = value {
        child.stdin.take().unwrap().write_all(key.as_bytes())?
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            "Secret Service unavailable or key missing",
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim_end().into())
}

#[cfg(windows)]
pub fn credential(base: &str, value: Option<&str>) -> io::Result<String> {
    use windows_sys::Win32::Security::Credentials::*;
    if base.contains('\0') {
        return Err(io::Error::other("Invalid endpoint"));
    }
    let mut target: Vec<u16> = format!("Yava Dota/{base}\0").encode_utf16().collect();
    // All buffers stay alive through the synchronous Win32 calls.
    unsafe {
        let ok = match value {
            Some("") => CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0),
            Some(key) => {
                let mut bytes = key.as_bytes().to_vec();
                let cred = CREDENTIALW {
                    Type: CRED_TYPE_GENERIC,
                    TargetName: target.as_mut_ptr(),
                    CredentialBlobSize: bytes.len().try_into().map_err(io::Error::other)?,
                    CredentialBlob: bytes.as_mut_ptr(),
                    Persist: CRED_PERSIST_LOCAL_MACHINE,
                    ..std::mem::zeroed()
                };
                CredWriteW(&cred, 0)
            }
            None => {
                let mut ptr = std::ptr::null_mut();
                if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
                    return Err(io::Error::last_os_error());
                }
                let result = if (*ptr).CredentialBlobSize == 0 {
                    String::new()
                } else {
                    String::from_utf8_lossy(std::slice::from_raw_parts(
                        (*ptr).CredentialBlob,
                        (*ptr).CredentialBlobSize as usize,
                    ))
                    .into_owned()
                };
                CredFree(ptr.cast());
                return Ok(result);
            }
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(String::new())
}
