use super::*;
use crate::node_host::TerminalAction;

#[derive(Default)]
pub(super) struct Terminals {
    next: u32,
    live: HashMap<u32, Terminal>,
}

struct Terminal {
    alias: String,
    custom: bool,
    start: Option<u32>,
}

impl Terminals {
    fn resolve(&self, key: &Value) -> Option<u32> {
        match key {
            Value::String(alias) => self.live.iter().find_map(|(&id, t)| (t.alias == *alias).then_some(id)),
            _ => u32::try_from(key.as_u64()?).ok().filter(|id| self.live.contains_key(id)),
        }
    }
}

impl Session {
    fn terminal_event(&self, id: u32, action: TerminalAction) {
        self.emit(Event::Terminal { root: self.files.root().into(), id, action });
    }

    pub(super) fn terminal_request(&mut self, method: &str, key: Value, value: Value, enter: bool) -> Result<()> {
        let known = self.terminals.resolve(&key);
        if method == "$createTerminal" {
            let Some(alias) = key.as_str().filter(|s| !s.is_empty() && s.len() <= 256) else { return Ok(()) };
            if known.is_some() || !value.is_object() || self.terminals.next >= i32::MAX as u32 { return Ok(()); }
            self.terminals.next += 1;
            let id = self.terminals.next;
            let title = value["name"].as_str().unwrap_or("Extension");
            // Resolve the temporary extension handle even on rejection so processId/close can settle.
            self.request("ExtHostTerminalService", "$acceptTerminalOpened", vec![json!(id), json!(alias), json!(title), value.clone()])?;
            if !self.trust.allows_tasks(self.files.root()) || self.terminals.live.len() >= 32 {
                self.request("ExtHostTerminalService", "$acceptTerminalClosed", vec![json!(id), Value::Null, json!(0)])?;
                self.emit(Event::Notification { level:"warn".into(), message:"Extension terminal blocked. Check workspace trust and the terminal limit.".into() });
                return Ok(());
            }
            self.terminals.live.insert(id, Terminal { alias:alias.into(), custom:value["isExtensionCustomPtyTerminal"] == true, start:None });
            self.terminal_event(id, TerminalAction::Create { config:value });
            return Ok(());
        }
        let Some(id) = known else { return Ok(()) };
        let custom = self.terminals.live[&id].custom;
        let action = match method {
            "$show" => TerminalAction::Show { preserve:value == true },
            "$hide" => TerminalAction::Hide,
            "$dispose" => TerminalAction::Dispose,
            "$sendText" | "$executeCommand" if self.trust.allows_tasks(self.files.root()) => {
                let Some(text) = value.as_str() else { return Ok(()) };
                TerminalAction::Send { text:text.into(), enter }
            }
            "$sendProcessData" if custom => {
                let Some(text) = value.as_str() else { return Ok(()) };
                TerminalAction::Data { text:text.into() }
            }
            "$sendProcessExit" if custom => TerminalAction::Exit { code:value.as_i64().and_then(|n| i32::try_from(n).ok()) },
            "$sendProcessProperty" if custom && value["type"] == "title" => {
                let Some(title) = value["value"].as_str() else { return Ok(()) };
                TerminalAction::Title { title:title.into() }
            }
            "$sendProcessReady" if custom && value.is_i64() => {
                self.request("ExtHostTerminalService", "$acceptTerminalProcessId", vec![json!(id), value])?;
                return Ok(());
            }
            _ => return Ok(()),
        };
        self.terminal_event(id, action);
        Ok(())
    }

    pub(super) fn terminal_start_reply(&mut self, req: u32, failed: bool) -> Result<bool> {
        let Some((&id, terminal)) = self.terminals.live.iter_mut().find(|(_, terminal)| terminal.start == Some(req)) else { return Ok(false) };
        terminal.start = None;
        if failed { self.terminal_event(id, TerminalAction::Dispose); }
        Ok(true)
    }

    pub(super) fn terminal_status(&mut self, msg: &Value) -> Result<()> {
        let stage = msg["stage"].as_str().unwrap_or_default();
        let data = &msg["data"];
        let id = self.terminals.resolve(&msg["id"]);
        if stage == "active" {
            self.request("ExtHostTerminalService", "$acceptActiveTerminalChanged", vec![json!(id)])?;
            return Ok(());
        }
        let Some(id) = id else { return Ok(()) };
        let custom = self.terminals.live[&id].custom;
        match stage {
            "started" | "resize" => {
                if stage == "started" {
                    if custom {
                        let req = self.request("ExtHostTerminalService", "$startExtensionTerminal", vec![json!(id), json!({"columns":data["columns"],"rows":data["rows"]})])?;
                        if let Some(terminal) = self.terminals.live.get_mut(&id) { terminal.start = Some(req); }
                    } else {
                        self.request("ExtHostTerminalService", "$acceptTerminalProcessId", vec![json!(id), data["pid"].clone()])?;
                    }
                }
                let size = vec![json!(id), data["columns"].clone(), data["rows"].clone()];
                self.request("ExtHostTerminalService", "$acceptTerminalDimensions", size.clone())?;
                self.request("ExtHostTerminalService", "$acceptTerminalMaximumDimensions", size.clone())?;
                if custom && stage == "resize" { self.request("ExtHostTerminalService", "$acceptProcessResize", size)?; }
            }
            "input" if custom => {
                self.request("ExtHostTerminalService", "$acceptProcessInput", vec![json!(id), data.clone()])?;
            }
            "title" => {
                self.request("ExtHostTerminalService", "$acceptTerminalTitleChange", vec![json!(id), data.clone()])?;
            }
            "closed" => {
                self.terminals.live.remove(&id);
                if custom && data["reason"] != 2 && data["reason"] != 0 {
                    self.request("ExtHostTerminalService", "$acceptProcessShutdown", vec![json!(id), json!(true)])?;
                }
                self.request("ExtHostTerminalService", "$acceptTerminalClosed", vec![json!(id), data["code"].clone(), data["reason"].clone()])?;
                self.request("ExtHostTerminalShellIntegration", "$closeTerminal", vec![json!(id)])?;
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_handles_do_not_alias_numeric_ids_or_tasks() {
        let mut terminals = Terminals::default();
        terminals.live.insert(7, Terminal { alias:"42".into(), custom:true, start:None });
        assert_eq!(terminals.resolve(&json!("42")), Some(7));
        assert_eq!(terminals.resolve(&json!(7)), Some(7));
        assert_eq!(terminals.resolve(&json!(42)), None);
        assert_eq!(terminals.resolve(&json!(0x80000007u32)), None);
        terminals.live.remove(&7);
        assert_eq!(terminals.resolve(&json!("42")), None);
    }
}
