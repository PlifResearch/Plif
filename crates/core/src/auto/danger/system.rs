use super::*;

pub(super) fn system_package(name: &str, args: &[Word]) -> bool {
    let sub = first(args);
    let changes = [
        "install",
        "remove",
        "purge",
        "upgrade",
        "dist-upgrade",
        "full-upgrade",
        "autoremove",
        "reinstall",
        "update",
        "uninstall",
        "add",
        "del",
        "refresh",
        "erase",
        "downgrade",
    ];
    match name {
        "apt" | "apt-get" | "dnf" | "yum" | "zypper" | "apk" | "snap" | "flatpak" | "brew" => {
            changes.contains(&sub) || matches!(sub, "in" | "rm")
        }
        "nix-env" => {
            short(args, 'i') || short(args, 'e') || short(args, 'u') || long(args, "--install")
        }
        "dpkg" => {
            has(args, &["-i", "-r", "-P"])
                || ["--install", "--remove", "--purge"]
                    .iter()
                    .any(|f| long(args, f))
        }
        "rpm" => args.iter().any(|a| {
            ["-i", "-U", "-e", "-F"]
                .iter()
                .any(|f| a.text.starts_with(f))
                || a.text == "--install"
                || a.text == "--erase"
        }),
        "pacman" => args.iter().any(|a| {
            a.text.starts_with("-R")
                || a.text.starts_with("-U")
                || a.text.starts_with("-S") && !a.text.contains(['s', 'i', 'l'])
                || a.text.starts_with("-Sy")
        }),
        "xbps-install" | "xbps-remove" => {
            !short(args, 'n') && !short(args, 'h') && !long(args, "--dry-run")
        }
        "emerge" => !short(args, 'p') && !short(args, 's') && !long(args, "--search"),
        "pip" | "pip3" => long(args, "--break-system-packages"),
        _ => false,
    }
}

pub(super) fn system_state(name: &str, args: &[Word]) -> bool {
    let sub = first(args);
    let states = [
        "start",
        "stop",
        "restart",
        "reload",
        "enable",
        "disable",
        "mask",
        "unmask",
        "kill",
        "isolate",
        "set-default",
        "daemon-reload",
        "daemon-reexec",
        "reboot",
        "poweroff",
        "halt",
        "suspend",
        "hibernate",
        "edit",
        "set-property",
        "revert",
        "try-restart",
        "reload-or-restart",
        "preset",
        "up",
        "down",
        "once",
        "load",
        "unload",
        "bootout",
        "bootstrap",
        "remove",
        "kickstart",
    ];
    let changes = |at: &[Word]| at.iter().any(|a| states.contains(&a.text.as_str()));
    match name {
        "systemctl" | "sv" | "launchctl" => states.contains(&sub),
        "service" | "rc-service" => changes(args),
        "crontab" => {
            !has(args, &["-l"]) && (has(args, &["-e", "-r", "-"]) || !operands(args).is_empty())
                || args.is_empty()
        }
        "shutdown" | "reboot" | "poweroff" | "halt" | "telinit" | "modprobe" | "rmmod"
        | "insmod" | "useradd" | "usermod" | "userdel" | "groupadd" | "groupdel" | "passwd"
        | "visudo" | "chpasswd" | "adduser" | "deluser" | "killall" => {
            !has(args, &["--help", "--version"])
        }
        "init" => matches!(sub, "0" | "6"),
        "sysctl" => short(args, 'w') || args.iter().any(|a| a.text.contains('=')),
        "iptables" | "ip6tables" => !has(args, &["-L", "-S", "--list", "--list-rules"]),
        "nft" => !matches!(sub, "list"),
        "ufw" => !matches!(sub, "status" | "version"),
        "ip" => has(args, &["add", "del", "delete", "set", "flush", "replace"]),
        "kill" => {
            let pids = if args
                .first()
                .is_some_and(|a| a.text == "-s" || a.text == "-n")
            {
                &args[2.min(args.len())..]
            } else if args.len() > 1 && args[0].text.starts_with('-') {
                &args[1..]
            } else {
                args
            };
            pids.iter().any(|a| a.text == "1" || a.text == "-1")
        }
        "pkill" => short(args, 'u') || short(args, 'U'),
        _ => false,
    }
}

pub(super) fn disk(name: &str, args: &[Word], sub: &str) -> bool {
    let listing = has(args, &["-l", "--list", "--help", "--version", "--show"]);
    match name {
        "fdisk" | "parted" | "sfdisk" | "gdisk" | "cfdisk" | "sgdisk" | "wipefs" => !listing,
        "blkdiscard" | "cryptsetup" | "lvremove" | "vgremove" | "pvremove" | "mdadm" | "umount"
        | "swapoff" => !listing,
        "swapon" => !listing && !args.is_empty(),
        "mount" => !listing && !args.is_empty(),
        "zfs" | "zpool" => sub == "destroy",
        _ => name.starts_with("mkfs"),
    }
}

pub(super) fn outbound(upto: &[Simple], name: &str, args: &[Word]) -> bool {
    let words = operands(args);
    let at = |i: usize| words.get(i).map_or("", |w| w.text.as_str());
    let among = |any: &[&str]| words.iter().any(|w| any.contains(&w.text.as_str()));
    let dry = long(args, "--dry-run") || name == "cargo" && short(args, 'n');
    match name {
        "npm" | "pnpm" | "yarn" => at(0) == "publish" && !dry,
        "cargo" => at(0) == "publish" && !dry,
        "twine" => at(0) == "upload",
        "gh" => {
            matches!((at(0), at(1)), ("repo" | "release", "delete"))
                || at(0) == "api"
                    && args.iter().any(|a| {
                        a.text.eq_ignore_ascii_case("DELETE")
                            || a.text == "-XDELETE"
                            || a.text == "--method=DELETE"
                    })
        }
        "terraform" | "tofu" => {
            among(&["destroy"])
                || among(&["apply"]) && has(args, &["-auto-approve", "--auto-approve"])
        }
        "kubectl" => among(&["delete"]),
        "aws" => at(0) == "s3" && matches!(at(1), "rm" | "rb"),
        "gcloud" | "az" => among(&["delete"]),
        "docker" | "podman" | "docker-compose" => {
            matches!(at(0), "volume" | "system") && matches!(at(1), "rm" | "prune")
                || among(&["down"]) && (short(args, 'v') || long(args, "--volumes"))
        }
        "dropdb" => true,
        "redis-cli" => words.iter().any(|w| {
            w.text.eq_ignore_ascii_case("flushall") || w.text.eq_ignore_ascii_case("flushdb")
        }),
        "psql" | "mysql" | "mariadb" | "sqlite3" => {
            let drops = |text: &str| {
                text.split(|c: char| !c.is_ascii_alphabetic())
                    .any(|w| w.eq_ignore_ascii_case("drop") || w.eq_ignore_ascii_case("truncate"))
            };
            let command = &upto[upto.len() - 1];
            args.iter().any(|a| drops(&a.text))
                || command.input.as_deref().is_some_and(drops)
                || command.piped_from.is_some_and(|i| {
                    upto.get(i)
                        .is_some_and(|c| c.words.iter().any(|w| drops(&w.text)))
                })
        }
        _ => false,
    }
}
