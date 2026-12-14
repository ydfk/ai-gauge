use std::{
    env,
    fs::{self, File},
    io::BufReader,
    path::PathBuf,
    process::ExitCode,
};

use minisign::SecretKeyBox;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn read_env_first(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| env::var(key).ok())
        .filter(|value| !value.is_empty())
}

fn run() -> Result<(), &'static str> {
    let mut args = env::args_os().skip(1);
    let input = args.next().map(PathBuf::from).ok_or("missing input path")?;
    let output = args
        .next()
        .map(PathBuf::from)
        .ok_or("missing signature path")?;
    if args.next().is_some() {
        return Err("unexpected arguments");
    }

    let encoded_key = read_env_first(&[
        "WINDOWS_SIGNING_PRIVATE_KEY",
        "NATIVE_WINDOWS_SIGNING_PRIVATE_KEY",
    ])
    .ok_or("signing key is not configured")?;
    // 私钥只在当前进程内解密，不写入磁盘或输出到日志。
    let key_box = SecretKeyBox::from_string(&encoded_key).map_err(|_| "invalid signing key")?;
    let key = match key_box.clone().into_unencrypted_secret_key() {
        Ok(key) => key,
        Err(_) => {
            let password = read_env_first(&[
                "WINDOWS_SIGNING_PRIVATE_KEY_PASSWORD",
                "NATIVE_WINDOWS_SIGNING_PRIVATE_KEY_PASSWORD",
            ])
            .unwrap_or_default();
            key_box
                .into_secret_key(Some(password))
                .map_err(|_| "unable to unlock signing key")?
        }
    };
    let file = File::open(input).map_err(|_| "unable to read update package")?;
    let signature = minisign::sign(None, &key, BufReader::new(file), None, None)
        .map_err(|_| "unable to sign update package")?;
    fs::write(output, signature.into_string()).map_err(|_| "unable to write signature")?;
    Ok(())
}
