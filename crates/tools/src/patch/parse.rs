#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileOp {
    Add {
        path: String,
        contents: String,
    },
    Delete {
        path: String,
    },
    Update {
        path: String,
        move_to: Option<String>,
        hunks: Vec<Hunk>,
    },
}

impl FileOp {
    pub(crate) fn path(&self) -> &str {
        match self {
            Self::Add { path, .. } | Self::Delete { path } | Self::Update { path, .. } => path,
        }
    }

    pub(crate) fn destination(&self) -> Option<&str> {
        match self {
            Self::Update { move_to, .. } => move_to.as_deref(),
            Self::Add { .. } | Self::Delete { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Hunk {
    pub(crate) anchor: Option<String>,
    pub(crate) old: Vec<String>,
    pub(crate) new: Vec<String>,
    pub(crate) at_eof: bool,
}

impl Hunk {
    fn has_lines(&self) -> bool {
        !self.old.is_empty() || !self.new.is_empty()
    }
}

const BEGIN: &str = "*** Begin Patch";
const END: &str = "*** End Patch";
const ADD: &str = "*** Add File: ";
const DELETE: &str = "*** Delete File: ";
const UPDATE: &str = "*** Update File: ";
const MOVE: &str = "*** Move to: ";
const END_OF_FILE: &str = "*** End of File";

pub(crate) fn parse(patch: &str) -> Result<Vec<FileOp>, String> {
    let lines: Vec<&str> = patch.trim().lines().collect();
    if lines.first().map(|line| line.trim()) != Some(BEGIN) {
        return Err(format!("The patch must start with `{BEGIN}`."));
    }
    if lines.len() < 2 || lines.last().map(|line| line.trim()) != Some(END) {
        return Err(format!("The patch must end with `{END}`."));
    }
    let body = &lines[1..lines.len() - 1];
    let mut ops = Vec::new();
    let mut index = 0;
    while index < body.len() {
        let line = body[index];
        if let Some(path) = line.strip_prefix(ADD) {
            index += 1;
            let mut contents = String::new();
            while index < body.len() && !is_header(body[index]) {
                let Some(added) = body[index].strip_prefix('+') else {
                    return Err(format!(
                        "Line `{}` in Add File {path}: every line of a new file must start with +.",
                        body[index]
                    ));
                };
                contents.push_str(added);
                contents.push('\n');
                index += 1;
            }
            ops.push(FileOp::Add {
                path: path.trim().to_owned(),
                contents,
            });
        } else if let Some(path) = line.strip_prefix(DELETE) {
            ops.push(FileOp::Delete {
                path: path.trim().to_owned(),
            });
            index += 1;
        } else if let Some(path) = line.strip_prefix(UPDATE) {
            index += 1;
            let move_to = match body.get(index).and_then(|line| line.strip_prefix(MOVE)) {
                Some(target) => {
                    index += 1;
                    Some(target.trim().to_owned())
                }
                None => None,
            };
            let (hunks, next) = parse_hunks(body, index, path.trim())?;
            index = next;
            if hunks.is_empty() && move_to.is_none() {
                return Err(format!("Update File {} has no hunks.", path.trim()));
            }
            ops.push(FileOp::Update {
                path: path.trim().to_owned(),
                move_to,
                hunks,
            });
        } else if line.trim().is_empty() {
            index += 1;
        } else {
            return Err(format!(
                "Unexpected line `{line}`. Expected `{ADD}`, `{UPDATE}` or `{DELETE}`."
            ));
        }
    }
    if ops.is_empty() {
        return Err("The patch is empty.".to_owned());
    }
    Ok(ops)
}

fn parse_hunks(body: &[&str], mut index: usize, path: &str) -> Result<(Vec<Hunk>, usize), String> {
    let mut hunks = Vec::new();
    let mut current = Hunk::default();
    while index < body.len() && !is_header(body[index]) {
        let line = body[index];
        if let Some(anchor) = line.strip_prefix("@@") {
            if current.has_lines() || current.anchor.is_some() {
                hunks.push(std::mem::take(&mut current));
            }
            let anchor = anchor.trim().trim_end_matches("@@").trim();
            current.anchor = (!anchor.is_empty()).then(|| anchor.to_owned());
        } else if line.trim_end() == END_OF_FILE {
            current.at_eof = true;
        } else if let Some(context) = line.strip_prefix(' ') {
            current.old.push(context.to_owned());
            current.new.push(context.to_owned());
        } else if let Some(removed) = line.strip_prefix('-') {
            current.old.push(removed.to_owned());
        } else if let Some(added) = line.strip_prefix('+') {
            current.new.push(added.to_owned());
        } else if line.is_empty() {
            current.old.push(String::new());
            current.new.push(String::new());
        } else {
            return Err(format!(
                "Line `{line}` in Update File {path}: hunk lines must start with a space (context), - (remove), + (add) or @@."
            ));
        }
        index += 1;
    }
    if current.has_lines() || current.anchor.is_some() {
        hunks.push(current);
    }
    Ok((hunks, index))
}

fn is_header(line: &str) -> bool {
    line.starts_with(ADD) || line.starts_with(DELETE) || line.starts_with(UPDATE)
}
