//! Console commands the server runs on a client (`BasePlayer.Command`, `ConsoleNetwork.
//! SendClientCommand`): `name "arg" "arg" …` as `ConsoleSystem.BuildCommand` writes it. Item
//! notes, the crafting queue, chat and toasts travel this way, not as RPCs.

#[derive(Debug, Clone, PartialEq)]
pub enum ConsoleEvent {
    /// `note.inv`: an item gain (or loss, negative); `name` and `reason` only on some paths.
    ItemNote { item: i32, amount: i32, name: String, reason: i32 },
    /// `note.craft_add`.
    CraftAdded { task: i32, item: i32, amount: i32, skin: u64 },
    /// `note.craft_start`: `seconds` for one item of the task.
    CraftStarted { task: i32, seconds: f32, amount: i32 },
    /// `note.craft_done`: `finished` false = cancelled; `amount` only when finished.
    CraftDone { task: i32, finished: bool, amount: i32 },
    /// `note.craft_fasttracked`.
    CraftFastTracked { task: i32 },
    /// `chat.add` (server lines: no name) and `chat.add2`. `channel`: `Chat.ChatChannel`.
    Chat { channel: i32, userid: u64, text: String, name: String, color: String, scale: f32 },
    /// `gametip.showtoast_translated`: `GameTip.Styles`, a phrase and its format arguments.
    Toast { style: i32, token: String, english: String, overlay: bool, args: Vec<String> },
    /// `baseplayer.showserverrestartwarning`.
    RestartWarning { seconds: i32, info: String },
    /// Any other command, split.
    Other { name: String, args: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleError {
    pub name: String,
    pub reason: &'static str,
}

/// The inverse of `ConsoleSystem.BuildCommand`: the name, then arguments that are quoted (with
/// `\"` for a quote inside) or bare words.
pub fn split(line: &str) -> (String, Vec<String>) {
    let mut chars = line.trim_start().chars().peekable();
    let mut name = String::new();
    while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
        name.push(c);
    }
    let mut args = Vec::new();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let Some(&first) = chars.peek() else { break };
        let mut arg = String::new();
        if first == '"' {
            chars.next();
            while let Some(c) = chars.next() {
                match c {
                    '\\' if chars.peek() == Some(&'"') => {
                        chars.next();
                        arg.push('"');
                    }
                    '"' => break,
                    other => arg.push(other),
                }
            }
        } else {
            while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                arg.push(c);
            }
        }
        args.push(arg);
    }
    (name, args)
}

struct Args<'a> {
    name: &'a str,
    args: &'a [String],
}

impl Args<'_> {
    fn fail(&self, reason: &'static str) -> ConsoleError {
        ConsoleError { name: self.name.to_owned(), reason }
    }

    fn text(&self, i: usize) -> Result<String, ConsoleError> {
        self.args.get(i).cloned().ok_or(self.fail("missing argument"))
    }

    fn num<T: std::str::FromStr>(&self, i: usize) -> Result<T, ConsoleError> {
        self.args.get(i).ok_or(self.fail("missing argument"))?.parse().map_err(|_| self.fail("not a number"))
    }

    fn num_or<T: std::str::FromStr>(&self, i: usize, default: T) -> Result<T, ConsoleError> {
        if i < self.args.len() { self.num(i) } else { Ok(default) }
    }

    /// C#'s `bool.ToString()`.
    fn flag(&self, i: usize) -> Result<bool, ConsoleError> {
        match self.args.get(i).map(String::as_str) {
            Some("True") => Ok(true),
            Some("False") => Ok(false),
            Some(_) => Err(self.fail("not a bool")),
            None => Err(self.fail("missing argument")),
        }
    }
}

/// A known command with arguments that do not read is an error; an unknown one is `Other`.
pub fn parse(line: &str) -> Result<ConsoleEvent, ConsoleError> {
    let (name, args) = split(line);
    let a = Args { name: &name, args: &args };
    Ok(match name.as_str() {
        "note.inv" => ConsoleEvent::ItemNote {
            item: a.num(0)?,
            // Gotcha: one writer passes `amount * -1f`, a float: "-3" or "-3.5".
            amount: a.num::<f32>(1)? as i32, // as-ok: a count the server formatted from a float
            name: if args.len() > 2 { a.text(2)? } else { String::new() },
            reason: a.num_or(3, 0)?,
        },
        "note.craft_add" => ConsoleEvent::CraftAdded { task: a.num(0)?, item: a.num(1)?, amount: a.num(2)?, skin: a.num(3)? },
        "note.craft_start" => ConsoleEvent::CraftStarted { task: a.num(0)?, seconds: a.num(1)?, amount: a.num(2)? },
        "note.craft_done" => ConsoleEvent::CraftDone { task: a.num(0)?, finished: a.num::<i32>(1)? != 0, amount: a.num_or(2, 0)? },
        "note.craft_fasttracked" => ConsoleEvent::CraftFastTracked { task: a.num(0)? },
        "chat.add" => ConsoleEvent::Chat {
            channel: a.num(0)?,
            userid: a.num(1)?,
            text: a.text(2)?,
            name: String::new(),
            color: String::new(),
            scale: 1.0,
        },
        "chat.add2" => ConsoleEvent::Chat {
            channel: a.num(0)?,
            userid: a.num(1)?,
            text: a.text(2)?,
            name: a.text(3)?,
            color: a.text(4)?,
            scale: a.num(5)?,
        },
        "gametip.showtoast_translated" => ConsoleEvent::Toast {
            style: a.num(0)?,
            token: a.text(1)?,
            english: a.text(2)?,
            overlay: a.flag(3)?,
            args: args.get(4..).unwrap_or_default().to_vec(),
        },
        "baseplayer.showserverrestartwarning" => ConsoleEvent::RestartWarning { seconds: a.num(0)?, info: a.text(1)? },
        _ => ConsoleEvent::Other { name, args },
    })
}
