use std::path::Path;

pub const OPT_OUT: &str = "DATABUNTU_NO_GPU_WORKAROUND";
const NVIDIA_MARKER: &str = "/proc/driver/nvidia/version";

pub struct Environment<'a> {
    pub nvidia: bool,
    pub wayland: bool,
    pub opted_out: bool,
    pub is_set: &'a dyn Fn(&str) -> bool,
}

pub fn opt_out_value(value: Option<&str>) -> bool {
    value.is_some_and(|v| !v.trim().is_empty() && v.trim() != "0")
}

pub fn workarounds(env: &Environment<'_>) -> Vec<(&'static str, &'static str)> {
    if !env.nvidia || env.opted_out {
        return Vec::new();
    }
    let mut vars = vec![("WEBKIT_DISABLE_DMABUF_RENDERER", "1")];
    if env.wayland {
        vars.push(("__NV_DISABLE_EXPLICIT_SYNC", "1"));
    }
    vars.retain(|(name, _)| !(env.is_set)(name));
    vars
}

pub fn apply() {
    let is_set = |name: &str| std::env::var_os(name).is_some();
    let env = Environment {
        nvidia: Path::new(NVIDIA_MARKER).exists(),
        wayland: std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
            || is_set("WAYLAND_DISPLAY"),
        opted_out: opt_out_value(std::env::var(OPT_OUT).ok().as_deref()),
        is_set: &is_set,
    };
    for (name, value) in workarounds(&env) {
        set_env(name, value);
    }
}

#[allow(unsafe_code)]
fn set_env(name: &str, value: &str) {
    unsafe { std::env::set_var(name, value) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(nvidia: bool, wayland: bool, set: &[&str]) -> Vec<&'static str> {
        let is_set = |name: &str| set.contains(&name);
        workarounds(&Environment {
            nvidia,
            wayland,
            opted_out: set.contains(&OPT_OUT),
            is_set: &is_set,
        })
        .into_iter()
        .map(|(name, _)| name)
        .collect()
    }

    #[test]
    fn nothing_without_nvidia() {
        assert!(run(false, true, &[]).is_empty());
    }

    #[test]
    fn x11_nvidia_disables_dmabuf_only() {
        assert_eq!(run(true, false, &[]), ["WEBKIT_DISABLE_DMABUF_RENDERER"]);
    }

    #[test]
    fn wayland_nvidia_also_disables_explicit_sync() {
        assert_eq!(
            run(true, true, &[]),
            [
                "WEBKIT_DISABLE_DMABUF_RENDERER",
                "__NV_DISABLE_EXPLICIT_SYNC"
            ]
        );
    }

    #[test]
    fn user_values_are_never_overridden() {
        assert_eq!(
            run(true, true, &["WEBKIT_DISABLE_DMABUF_RENDERER"]),
            ["__NV_DISABLE_EXPLICIT_SYNC"]
        );
    }

    #[test]
    fn opt_out_disables_everything() {
        assert!(run(true, true, &[OPT_OUT]).is_empty());
    }
}

#[cfg(test)]
mod opt_out_tests {
    use super::opt_out_value;

    #[test]
    fn only_non_empty_non_zero_values_opt_out() {
        assert!(opt_out_value(Some("1")));
        assert!(opt_out_value(Some("yes")));
        assert!(!opt_out_value(Some("0")));
        assert!(!opt_out_value(Some("")));
        assert!(!opt_out_value(None));
    }
}
