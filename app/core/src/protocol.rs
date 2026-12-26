//! What the app may ask the elevated helper to do, and how the helper answers.
//!
//! The helper has two doors. `setup`, `surround` and `cleanup` run through the Windows permission prompt. `attach` and `detach`
//! also run through a scheduled task that the user approved during setup, so connecting new headphones asks nothing. The task
//! accepts one string from any program of that user, so it is parsed strictly here and can only name an action and a device.

use crate::render::is_guid;
use serde::{Deserialize, Serialize};

pub const TASK_NAME: &str = "Vellotone device helper";
/// Raised when the helper's behaviour changes; an older installed copy is then replaced at the next permission prompt.
pub const HELPER_VERSION: u32 = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum TaskRequest {
    Attach(String),
    Detach(String),
}

/// "attach <guid> <ticket>" or "detach <guid> <ticket>"; the ticket only names the answer.
pub fn parse_task(arg: &str) -> Option<(TaskRequest, u64)> {
    let mut it = arg.split(' ');
    let (action, guid, ticket) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || !is_guid(guid) || ticket.len() > 19 || !ticket.bytes().all(|b| b.is_ascii_digit()) { return None }
    let req = match action {
        "attach" => TaskRequest::Attach(guid.into()),
        "detach" => TaskRequest::Detach(guid.into()),
        _ => return None,
    };
    Some((req, ticket.parse().ok()?))
}

/// Written by the helper to Program Files\Vellotone\helper.json after every step.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub ticket: u64,
    pub done: bool,
    pub ok: bool,
    /// What is happening now, in words for the user.
    pub step: String,
    pub percent: u8,
    pub error: String,
    pub log: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    const G: &str = "15bf11d1-a811-48d1-af75-65c106b07f8d";

    #[test]
    fn only_the_two_device_actions_pass() {
        assert_eq!(parse_task(&format!("attach {G} 7")), Some((TaskRequest::Attach(G.into()), 7)));
        assert_eq!(parse_task(&format!("detach {G} 7")), Some((TaskRequest::Detach(G.into()), 7)));
        for bad in [format!("setup {G} 7"), format!("attach {G}"), format!("attach {G} 7 x"), format!("attach {G} -7"),
                    "attach ..\\..\\x 7".into(), format!("attach {G}\" 7"), String::new(), format!("attach  {G} 7")] {
            assert_eq!(parse_task(&bad), None, "{bad}");
        }
    }
}
