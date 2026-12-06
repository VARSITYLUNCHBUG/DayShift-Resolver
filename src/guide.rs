//! The text behind the F1 window and `show guide`. Only states what's been verified, and says so
//! where something hasn't been.

/// What turns on the log that match detection reads.
pub const LAUNCH_OPTIONS: &str = "-condebug -lognetapi";

/// One part of the guide, for a screen that shows them apart.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Empty for the introduction.
    pub title: String,
    pub lines: Vec<String>,
}

/// Headings are all capitals at the start of a line.
fn is_heading(line: &str) -> bool {
    line.starts_with(|c: char| c.is_ascii_uppercase())
        && !line.chars().any(|c| c.is_ascii_lowercase())
}

/// The guide split at its headings, without the blank lines around each part.
pub fn sections() -> Vec<Section> {
    let mut sections = vec![Section {
        title: String::new(),
        lines: Vec::new(),
    }];
    for line in GUIDE.lines() {
        if is_heading(line) {
            sections.push(Section {
                title: line.to_string(),
                lines: Vec::new(),
            });
        } else if let Some(section) = sections.last_mut()
            && !(section.lines.is_empty() && line.is_empty())
        {
            section.lines.push(line.to_string());
        }
    }
    for section in &mut sections {
        while section.lines.last().is_some_and(String::is_empty) {
            section.lines.pop();
        }
    }
    sections
}

const GUIDE: &str = r"Test your connection in a custom game before you trust it in a real match.
Work through the steps in order.


WHAT DAYSHIFT RESOLVER DOES

DayShift Resolver blocks every Steam relay except the server you pick, until
you pick again or restart the PC. It chooses which relays the game can reach.
It does not make any route faster, and no setting lowers ping beyond choosing
a route.

A strict pick also removes the backup relay the game normally keeps. To keep a
failover route, set a default backup on Advanced (F3).


STEP 1: TURN ON LOGGING

The connection check on Advanced (F3) reads the game's own log, so the game
has to write one.

  1. In Steam, open your Library.
  2. Right-click Deadlock and choose Properties.
  3. On the General tab, find Launch Options.
  4. Add this text:

         -condebug -lognetapi

  5. Close the window.

The log is written here, inside your Steam library:

  steamapps\common\Deadlock\game\citadel\console.log

The game rewrites this file every time it starts. Copy it first if you want to
keep one. To read a different game's log, set its path on Advanced (F3).


STEP 2: PICK YOUR SERVER

  1. Choose your server in the DayShift Resolver dropdown. Type to search by
     city, code or region.
  2. Start the game. If it's already running, Home says so when the game
     needs a restart, and Connection details on Advanced explains why.
     Restart only the game. Steam can stay open.

The game measures relay pings only when it starts, and matchmaking uses that
measurement. The block changes at once, but the game only sees a new pick after
it restarts. Restarting Steam doesn't help, because the game does its own relay
pinging.

A pick made during a match waits for the match to end, so the switch doesn't cut
it. 'clear pending' cancels the wait. 'set pick <server> --now' doesn't wait.


STEP 3: TEST IN A CUSTOM GAME

A custom game puts no match at risk, so use it to prove the setup first.

  1. Create a private lobby and start the game.
  2. Wait until you're in the match, then stay connected for at least 2 minutes.
  3. Leave the match.

A solo hideout doesn't count. It runs on your own PC, so it uses no relay and
tells you nothing about the route.

A private lobby can be hosted on a server you blocked, and then it fails to
connect. If that happens, leave and create the lobby again.


STEP 4: READ THE REPORT

Press F3 and find Connection check on Advanced. Findings are near the top,
each marked with one of these:

  OK     This was checked and looks right.
  CHECK  This doesn't match what you asked for. Read the advice with it.
  NOTE   Something worth knowing. Nothing is wrong.

A working strict pick looks like this:

  Relays: 1 valid    The game could reach only the site you picked.
  Primary            On the site you picked.
  Backups            None. That's expected with no backup set.

What each CHECK usually means:

  More relays valid than sites open
      The block wasn't on when the game measured. Pick first, then restart the
      game. Close any other server picker, since its rules still apply.

  Primary isn't your pick
      The game connected somewhere else. Check that the log is from after your
      pick.

  Backup outside your open sites
      The game selected a relay that should have been blocked. If you cleared
      the block during that match, this is expected. If not, repeat the test
      with the block held and note the result.

  No relay valid
      The game could reach no relay. Check that your pick has relays online, and
      that no other tool is blocking them.

If the report says there's no SDR connection, that test didn't use a relay and
proves nothing about the route. One private lobby tested so far did connect
through a relay, but this hasn't been checked more widely.


STEP 5: MOVE TO A REAL MATCH

When the custom game passes, play a real match and press F3 again afterwards.
The report covers each connection in the log.


STEP 6: LEAVE LOGGING ON

Keep the launch options from step 1. Connection Hold reads the game's log to
see when you're in a match, so a pick made mid-match waits instead of cutting
it. Without the log, a pick applies at once, even mid-match, and Connection
Hold says No log. The game starts its log again each time it launches, so the
file only ever holds the current session. Blocking works without the log.


WHAT THE NUMBERS MEAN

Home stays short. Connection details on Advanced shows these, with an
explanation when you hover a value.

Direct
    A ping from this PC straight to your pick. A game's real path can differ, so
    don't read it as your in-game ping.

Game
    The figure the game itself wrote to its log, with the time it was written.
    It's the last known value and it isn't live, because the game only logs it
    when it measures or connects. It needs the launch options from step 1.

Connection Hold
    In match      A pick that closes this match's server waits for it to end.
    ... after     A pick is waiting, and applies when the match ends.
    Measuring     The game is running and hasn't measured yet.
    Checking      The game is open and its log hasn't been written yet.
    Ready         The game measured your pick and no blocked server.
    Restart game  The game measured before this pick. Restart only the game.
    Next launch   The game will measure your pick when it starts.
    No log        The game isn't writing its log, so a pick applies at once.


IF YOU USE EXITLAG

You don't need ExitLag to use DayShift Resolver. If you do use it:

  1. Choose the same server in ExitLag as in DayShift Resolver. A block can't
     change where ExitLag routes.
  2. The Game row is labelled ExitLag while ExitLag is running. A running
     ExitLag doesn't prove that the game was boosted at that moment.
  3. Direct doesn't go through ExitLag, so the two can differ a lot.
  4. If the report says the route looks slower than direct, try another route or
     server in ExitLag.


KEYS

  F1    This help
  F2    Settings
  F3    Advanced: connection check and details
  `     Console, on Advanced
  Esc   Back to Home, or cancel a dropdown search
";

pub fn lines() -> Vec<String> {
    GUIDE.lines().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_is_plain_ascii_and_fits_the_window() {
        for line in lines() {
            assert!(line.is_ascii(), "{line}");
            assert!(line.len() <= 80, "too long: {line}");
        }
    }

    #[test]
    fn the_guide_covers_the_steps_in_order() {
        let text = lines().join("\n");
        let at = |part: &str| text.find(part).unwrap_or_else(|| panic!("missing {part}"));
        assert!(at("TURN ON LOGGING") < at("PICK YOUR SERVER"));
        assert!(at("PICK YOUR SERVER") < at("CUSTOM GAME\n"));
        assert!(at("CUSTOM GAME\n") < at("READ THE REPORT"));
        assert!(at("READ THE REPORT") < at("REAL MATCH"));
        assert!(at("REAL MATCH") < at("LEAVE LOGGING ON"));
        assert!(text.contains("-condebug -lognetapi"));
    }

    #[test]
    fn the_guide_splits_at_its_headings() {
        let sections = sections();
        assert_eq!(sections[0].title, "");
        assert_eq!(
            sections[0].lines[0],
            "Test your connection in a custom game before you trust it in a real match."
        );
        let keys = sections.last().unwrap();
        assert_eq!(keys.title, "KEYS");
        assert!(keys.lines[0].contains("F1"));
        for section in &sections {
            assert!(!section.lines.is_empty(), "{}", section.title);
            assert_ne!(section.lines.last().map(String::as_str), Some(""));
        }
    }

    #[test]
    fn exitlag_is_only_in_its_own_section() {
        let text = lines().join("\n");
        let section = text.find("IF YOU USE EXITLAG").unwrap();
        assert!(!text[..section].contains("ExitLag"));
        let keys = text.find("KEYS").unwrap();
        assert!(!text[keys..].contains("ExitLag"));
    }
}
