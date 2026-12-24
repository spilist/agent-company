// Generated from workspace/duty/spec/Duty.lean.
pub const RULES: &str = "An occurrence of a standing condition begins when the condition is seen at attention, or has stayed unknown longer than the time its reporter states. It ends when the condition has been reported fine for the settle time its reporter states, or is no longer reported. A passage through unknown or a shorter flap to fine does not end it. Its owner is the session named in the reporter's check file unless that session is unknown, gone or main, in which case it has none. The reporter tells the owner once per open occurrence. Without an owner it tells main only if the check opts in and is still at attention or unknown. A reporter that stays silent longer than its stated time is one outage, whatever the number of its conditions, and the controller tells main once per outage. An outage ends once the reporter has reported again for its settle time. The board says beside an open occurrence whether an owner was told, main was told or nobody yet. Request keys beginning with duty- are reserved: an actor may use only the key of its own post, which ends in its own name.\n";

/// The key of the one post about an occurrence: its number, then its author.
pub fn duty_key(number: u64, author: &str) -> String {
    format!("duty-occurrence-{number}-{author}")
}

/// Whether an actor may use a request key: any key outside the reserved prefix, and inside it
/// only the key of its own post.
pub fn key_allowed(actor: &str, key: &str) -> bool {
    if !key.starts_with("duty-") {
        return true;
    }
    key.strip_prefix("duty-occurrence-").is_some_and(|rest| {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && rest[digits..].strip_prefix('-') == Some(actor)
    })
}

/// Whether a character is not shown and can reorder or hide what follows.
#[rustfmt::skip]
pub fn hidden(character: char) -> bool {
    matches!(character as u32,
        | 173..=173
        | 1536..=1541
        | 1564..=1564
        | 1757..=1757
        | 1807..=1807
        | 2192..=2193
        | 2274..=2274
        | 6158..=6158
        | 8203..=8207
        | 8232..=8238
        | 8288..=8303
        | 65279..=65279
        | 65529..=65531
        | 69821..=69821
        | 69837..=69837
        | 78896..=78911
        | 113824..=113827
        | 119155..=119162
        | 917505..=917505
        | 917536..=917631
    )
}

#[test]
#[rustfmt::skip]
fn duty_bridge() {
    let points = [173, 1536, 1537, 1538, 1539, 1540, 1541, 1564, 1757, 1807, 2192, 2193, 2274, 6158, 8203, 8204, 8205, 8206, 8207, 8232, 8233, 8234, 8235, 8236, 8237, 8238, 8288, 8289, 8290, 8291, 8292, 8293, 8294, 8295, 8296, 8297, 8298, 8299, 8300, 8301, 8302, 8303, 65279, 65529, 65530, 65531, 69821, 69837, 78896, 78897, 78898, 78899, 78900, 78901, 78902, 78903, 78904, 78905, 78906, 78907, 78908, 78909, 78910, 78911, 113824, 113825, 113826, 113827, 119155, 119156, 119157, 119158, 119159, 119160, 119161, 119162, 917505, 917536, 917537, 917538, 917539, 917540, 917541, 917542, 917543, 917544, 917545, 917546, 917547, 917548, 917549, 917550, 917551, 917552, 917553, 917554, 917555, 917556, 917557, 917558, 917559, 917560, 917561, 917562, 917563, 917564, 917565, 917566, 917567, 917568, 917569, 917570, 917571, 917572, 917573, 917574, 917575, 917576, 917577, 917578, 917579, 917580, 917581, 917582, 917583, 917584, 917585, 917586, 917587, 917588, 917589, 917590, 917591, 917592, 917593, 917594, 917595, 917596, 917597, 917598, 917599, 917600, 917601, 917602, 917603, 917604, 917605, 917606, 917607, 917608, 917609, 917610, 917611, 917612, 917613, 917614, 917615, 917616, 917617, 917618, 917619, 917620, 917621, 917622, 917623, 917624, 917625, 917626, 917627, 917628, 917629, 917630, 917631];
    assert!((char::MIN..=char::MAX).filter(|&c| hidden(c)).map(u32::from).eq(points));
    for (age, actor, own, cases) in [
        (0u64, "worker-a", "duty-occurrence-0-worker-a", [("duty-occurrence-0-worker-a", true), ("duty-occurrence-0-worker-b", false), ("duty-occurrence-0-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-0", true), ("duty-occurrence-0worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (0u64, "worker-b", "duty-occurrence-0-worker-b", [("duty-occurrence-0-worker-b", true), ("duty-occurrence-0-worker-b", true), ("duty-occurrence-0-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-0", true), ("duty-occurrence-0worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (0u64, "controller", "duty-occurrence-0-controller", [("duty-occurrence-0-controller", true), ("duty-occurrence-0-worker-b", false), ("duty-occurrence-0-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-0", true), ("duty-occurrence-0controller", false), ("duty-occurrence-１-controller", false)]),
        (0u64, "a", "duty-occurrence-0-a", [("duty-occurrence-0-a", true), ("duty-occurrence-0-worker-b", false), ("duty-occurrence-0-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-0", true), ("duty-occurrence-0a", false), ("duty-occurrence-１-a", false)]),
        (0u64, "a-occurrence-1", "duty-occurrence-0-a-occurrence-1", [("duty-occurrence-0-a-occurrence-1", true), ("duty-occurrence-0-worker-b", false), ("duty-occurrence-0-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-0", true), ("duty-occurrence-0a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (0u64, "한-2", "duty-occurrence-0-한-2", [("duty-occurrence-0-한-2", true), ("duty-occurrence-0-worker-b", false), ("duty-occurrence-0-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-0", true), ("duty-occurrence-0한-2", false), ("duty-occurrence-１-한-2", false)]),
        (33u64, "worker-a", "duty-occurrence-33-worker-a", [("duty-occurrence-33-worker-a", true), ("duty-occurrence-33-worker-b", false), ("duty-occurrence-33-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-33", true), ("duty-occurrence-33worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (33u64, "worker-b", "duty-occurrence-33-worker-b", [("duty-occurrence-33-worker-b", true), ("duty-occurrence-33-worker-b", true), ("duty-occurrence-33-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-33", true), ("duty-occurrence-33worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (33u64, "controller", "duty-occurrence-33-controller", [("duty-occurrence-33-controller", true), ("duty-occurrence-33-worker-b", false), ("duty-occurrence-33-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-33", true), ("duty-occurrence-33controller", false), ("duty-occurrence-１-controller", false)]),
        (33u64, "a", "duty-occurrence-33-a", [("duty-occurrence-33-a", true), ("duty-occurrence-33-worker-b", false), ("duty-occurrence-33-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-33", true), ("duty-occurrence-33a", false), ("duty-occurrence-１-a", false)]),
        (33u64, "a-occurrence-1", "duty-occurrence-33-a-occurrence-1", [("duty-occurrence-33-a-occurrence-1", true), ("duty-occurrence-33-worker-b", false), ("duty-occurrence-33-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-33", true), ("duty-occurrence-33a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (33u64, "한-2", "duty-occurrence-33-한-2", [("duty-occurrence-33-한-2", true), ("duty-occurrence-33-worker-b", false), ("duty-occurrence-33-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-33", true), ("duty-occurrence-33한-2", false), ("duty-occurrence-１-한-2", false)]),
        (34u64, "worker-a", "duty-occurrence-34-worker-a", [("duty-occurrence-34-worker-a", true), ("duty-occurrence-34-worker-b", false), ("duty-occurrence-34-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-34", true), ("duty-occurrence-34worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (34u64, "worker-b", "duty-occurrence-34-worker-b", [("duty-occurrence-34-worker-b", true), ("duty-occurrence-34-worker-b", true), ("duty-occurrence-34-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-34", true), ("duty-occurrence-34worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (34u64, "controller", "duty-occurrence-34-controller", [("duty-occurrence-34-controller", true), ("duty-occurrence-34-worker-b", false), ("duty-occurrence-34-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-34", true), ("duty-occurrence-34controller", false), ("duty-occurrence-１-controller", false)]),
        (34u64, "a", "duty-occurrence-34-a", [("duty-occurrence-34-a", true), ("duty-occurrence-34-worker-b", false), ("duty-occurrence-34-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-34", true), ("duty-occurrence-34a", false), ("duty-occurrence-１-a", false)]),
        (34u64, "a-occurrence-1", "duty-occurrence-34-a-occurrence-1", [("duty-occurrence-34-a-occurrence-1", true), ("duty-occurrence-34-worker-b", false), ("duty-occurrence-34-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-34", true), ("duty-occurrence-34a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (34u64, "한-2", "duty-occurrence-34-한-2", [("duty-occurrence-34-한-2", true), ("duty-occurrence-34-worker-b", false), ("duty-occurrence-34-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-34", true), ("duty-occurrence-34한-2", false), ("duty-occurrence-１-한-2", false)]),
        (35u64, "worker-a", "duty-occurrence-35-worker-a", [("duty-occurrence-35-worker-a", true), ("duty-occurrence-35-worker-b", false), ("duty-occurrence-35-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-35", true), ("duty-occurrence-35worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (35u64, "worker-b", "duty-occurrence-35-worker-b", [("duty-occurrence-35-worker-b", true), ("duty-occurrence-35-worker-b", true), ("duty-occurrence-35-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-35", true), ("duty-occurrence-35worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (35u64, "controller", "duty-occurrence-35-controller", [("duty-occurrence-35-controller", true), ("duty-occurrence-35-worker-b", false), ("duty-occurrence-35-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-35", true), ("duty-occurrence-35controller", false), ("duty-occurrence-１-controller", false)]),
        (35u64, "a", "duty-occurrence-35-a", [("duty-occurrence-35-a", true), ("duty-occurrence-35-worker-b", false), ("duty-occurrence-35-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-35", true), ("duty-occurrence-35a", false), ("duty-occurrence-１-a", false)]),
        (35u64, "a-occurrence-1", "duty-occurrence-35-a-occurrence-1", [("duty-occurrence-35-a-occurrence-1", true), ("duty-occurrence-35-worker-b", false), ("duty-occurrence-35-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-35", true), ("duty-occurrence-35a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (35u64, "한-2", "duty-occurrence-35-한-2", [("duty-occurrence-35-한-2", true), ("duty-occurrence-35-worker-b", false), ("duty-occurrence-35-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-35", true), ("duty-occurrence-35한-2", false), ("duty-occurrence-１-한-2", false)]),
        (36u64, "worker-a", "duty-occurrence-36-worker-a", [("duty-occurrence-36-worker-a", true), ("duty-occurrence-36-worker-b", false), ("duty-occurrence-36-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-36", true), ("duty-occurrence-36worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (36u64, "worker-b", "duty-occurrence-36-worker-b", [("duty-occurrence-36-worker-b", true), ("duty-occurrence-36-worker-b", true), ("duty-occurrence-36-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-36", true), ("duty-occurrence-36worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (36u64, "controller", "duty-occurrence-36-controller", [("duty-occurrence-36-controller", true), ("duty-occurrence-36-worker-b", false), ("duty-occurrence-36-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-36", true), ("duty-occurrence-36controller", false), ("duty-occurrence-１-controller", false)]),
        (36u64, "a", "duty-occurrence-36-a", [("duty-occurrence-36-a", true), ("duty-occurrence-36-worker-b", false), ("duty-occurrence-36-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-36", true), ("duty-occurrence-36a", false), ("duty-occurrence-１-a", false)]),
        (36u64, "a-occurrence-1", "duty-occurrence-36-a-occurrence-1", [("duty-occurrence-36-a-occurrence-1", true), ("duty-occurrence-36-worker-b", false), ("duty-occurrence-36-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-36", true), ("duty-occurrence-36a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (36u64, "한-2", "duty-occurrence-36-한-2", [("duty-occurrence-36-한-2", true), ("duty-occurrence-36-worker-b", false), ("duty-occurrence-36-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-36", true), ("duty-occurrence-36한-2", false), ("duty-occurrence-１-한-2", false)]),
        (37u64, "worker-a", "duty-occurrence-37-worker-a", [("duty-occurrence-37-worker-a", true), ("duty-occurrence-37-worker-b", false), ("duty-occurrence-37-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-37", true), ("duty-occurrence-37worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (37u64, "worker-b", "duty-occurrence-37-worker-b", [("duty-occurrence-37-worker-b", true), ("duty-occurrence-37-worker-b", true), ("duty-occurrence-37-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-37", true), ("duty-occurrence-37worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (37u64, "controller", "duty-occurrence-37-controller", [("duty-occurrence-37-controller", true), ("duty-occurrence-37-worker-b", false), ("duty-occurrence-37-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-37", true), ("duty-occurrence-37controller", false), ("duty-occurrence-１-controller", false)]),
        (37u64, "a", "duty-occurrence-37-a", [("duty-occurrence-37-a", true), ("duty-occurrence-37-worker-b", false), ("duty-occurrence-37-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-37", true), ("duty-occurrence-37a", false), ("duty-occurrence-１-a", false)]),
        (37u64, "a-occurrence-1", "duty-occurrence-37-a-occurrence-1", [("duty-occurrence-37-a-occurrence-1", true), ("duty-occurrence-37-worker-b", false), ("duty-occurrence-37-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-37", true), ("duty-occurrence-37a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (37u64, "한-2", "duty-occurrence-37-한-2", [("duty-occurrence-37-한-2", true), ("duty-occurrence-37-worker-b", false), ("duty-occurrence-37-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-37", true), ("duty-occurrence-37한-2", false), ("duty-occurrence-１-한-2", false)]),
        (18446744073709551615u64, "worker-a", "duty-occurrence-18446744073709551615-worker-a", [("duty-occurrence-18446744073709551615-worker-a", true), ("duty-occurrence-18446744073709551615-worker-b", false), ("duty-occurrence-18446744073709551615-a-occurrence-1", false), ("duty-occurrence--worker-a", false), ("duty-worker-a", false), ("request-18446744073709551615", true), ("duty-occurrence-18446744073709551615worker-a", false), ("duty-occurrence-１-worker-a", false)]),
        (18446744073709551615u64, "worker-b", "duty-occurrence-18446744073709551615-worker-b", [("duty-occurrence-18446744073709551615-worker-b", true), ("duty-occurrence-18446744073709551615-worker-b", true), ("duty-occurrence-18446744073709551615-a-occurrence-1", false), ("duty-occurrence--worker-b", false), ("duty-worker-b", false), ("request-18446744073709551615", true), ("duty-occurrence-18446744073709551615worker-b", false), ("duty-occurrence-１-worker-b", false)]),
        (18446744073709551615u64, "controller", "duty-occurrence-18446744073709551615-controller", [("duty-occurrence-18446744073709551615-controller", true), ("duty-occurrence-18446744073709551615-worker-b", false), ("duty-occurrence-18446744073709551615-a-occurrence-1", false), ("duty-occurrence--controller", false), ("duty-controller", false), ("request-18446744073709551615", true), ("duty-occurrence-18446744073709551615controller", false), ("duty-occurrence-１-controller", false)]),
        (18446744073709551615u64, "a", "duty-occurrence-18446744073709551615-a", [("duty-occurrence-18446744073709551615-a", true), ("duty-occurrence-18446744073709551615-worker-b", false), ("duty-occurrence-18446744073709551615-a-occurrence-1", false), ("duty-occurrence--a", false), ("duty-a", false), ("request-18446744073709551615", true), ("duty-occurrence-18446744073709551615a", false), ("duty-occurrence-１-a", false)]),
        (18446744073709551615u64, "a-occurrence-1", "duty-occurrence-18446744073709551615-a-occurrence-1", [("duty-occurrence-18446744073709551615-a-occurrence-1", true), ("duty-occurrence-18446744073709551615-worker-b", false), ("duty-occurrence-18446744073709551615-a-occurrence-1", true), ("duty-occurrence--a-occurrence-1", false), ("duty-a-occurrence-1", false), ("request-18446744073709551615", true), ("duty-occurrence-18446744073709551615a-occurrence-1", false), ("duty-occurrence-１-a-occurrence-1", false)]),
        (18446744073709551615u64, "한-2", "duty-occurrence-18446744073709551615-한-2", [("duty-occurrence-18446744073709551615-한-2", true), ("duty-occurrence-18446744073709551615-worker-b", false), ("duty-occurrence-18446744073709551615-a-occurrence-1", false), ("duty-occurrence--한-2", false), ("duty-한-2", false), ("request-18446744073709551615", true), ("duty-occurrence-18446744073709551615한-2", false), ("duty-occurrence-１-한-2", false)]),
    ] {
        assert_eq!(duty_key(age, actor), own);
        for (key, allowed) in cases {
            assert_eq!(key_allowed(actor, key), allowed, "{actor} {key}");
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sample_limit() -> u64 {
    500
}

/// The series is oldest first. Apply the count bound after age pruning.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sample_start(count: u64) -> u64 {
    count.saturating_sub(sample_limit())
}

/// A budget state is unknown (0), healthy (1), warning (2) or abnormal (3). Abnormal ends only when
/// every compared reading is back under the budget.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn budget_step(level: u64, valid: bool, over: bool, under: bool, warning: bool, healthy: bool) -> u64 {
    if !valid {
        level
    } else if over {
        3
    } else if healthy {
        1
    } else if level == 3 {
        if under {
            2
        } else {
            3
        }
    } else if warning {
        2
    } else {
        level
    }
}

/// How long a reading stays recent enough to confirm a healthy budget.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn stale_seconds() -> u64 {
    172800
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn healthy_age(age: Option<u64>) -> bool {
    match age {
        None => false,
        Some(n) => {
            if n <= stale_seconds() {
                true
            } else {
                false
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerfLevel {
    Unknown,
    Ok,
    Warning,
    Attention,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn perf_level_stored(x: PerfLevel) -> String {
    match x {
        PerfLevel::Unknown => "unknown".to_owned(),
        PerfLevel::Ok => "ok".to_owned(),
        PerfLevel::Warning => "warning".to_owned(),
        PerfLevel::Attention => "attention".to_owned(),
    }
}

/// Both measurements must confirm health, and any warning or breach takes precedence.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn aggregate_level(latency: u64, size: u64, latency_fresh: bool, size_fresh: bool) -> PerfLevel {
    if (latency == 3) || (size == 3) {
        PerfLevel::Attention
    } else if (latency == 2) || (size == 2) {
        PerfLevel::Warning
    } else if (((latency == 1) && (size == 1)) && latency_fresh) && size_fresh {
        PerfLevel::Ok
    } else {
        PerfLevel::Unknown
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn stale_age(age: Option<u64>) -> bool {
    match age {
        None => false,
        Some(n) => {
            if stale_seconds() < n {
                true
            } else {
                false
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn stale(first: Option<u64>, compressed: Option<u64>) -> bool {
    stale_age(first) || stale_age(compressed)
}

/// How long a condition may stay unknown before that is an occurrence, when its reporter states
/// no time of its own.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn default_unknown_seconds() -> u64 {
    900
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn maximum_unknown_seconds() -> u64 {
    86400
}

/// How long a condition must have been reported fine before its occurrence ends, when its
/// reporter states no time of its own.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn default_settle_seconds() -> u64 {
    300
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn maximum_settle_seconds() -> u64 {
    86400
}

/// The count that is read covers this many days, and the record keeps more than that.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn count_days() -> u64 {
    7
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kept_days() -> u64 {
    35
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kept_rows() -> u64 {
    2000
}

/// The record keeps an occurrence while it is recent enough and among the newest.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kept(age_days: u64, rank: u64) -> bool {
    (age_days <= kept_days()) && (rank < kept_rows())
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn valid_unknown_seconds(seconds: u64) -> bool {
    (1 <= seconds) && (seconds <= maximum_unknown_seconds())
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn valid_settle_seconds(seconds: u64) -> bool {
    seconds <= maximum_settle_seconds()
}

/// Fine has settled once it has been reported for the stated time.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn settling(age: u64, limit: u64) -> bool {
    limit <= age
}

/// Unknown has lasted once it is older than the stated time.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn lasting(age: u64, limit: u64) -> bool {
    limit < age
}

/// What the controller sees of a standing condition: its reported level, `silent` when its
/// reporter has gone quiet, or `absent` once its reporter no longer names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Ok,
    Attention,
    Unknown,
    Silent,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Attention,
    Unknown,
}

/// The name a cause is stored under.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cause_stored(x: Cause) -> String {
    match x {
        Cause::Attention => "attention".to_owned(),
        Cause::Unknown => "unknown".to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    Begin(Cause),
    Finish,
}

/// What one sight of a condition does to its occurrence. An occurrence begins when a condition
/// with none is seen at attention, or has stayed unknown longer than the stated time. It ends when
/// the condition has been reported fine for the settle time, or is no longer reported at all. A
/// reporter that went quiet neither begins nor ends it: that is the reporter's outage.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn change(active: bool, seen: Seen, lasted: bool, settled: bool) -> Change {
    match (active, seen) {
        (false, Seen::Attention) => Change::Begin(Cause::Attention),
        (false, Seen::Unknown) => {
            if lasted {
                Change::Begin(Cause::Unknown)
            } else {
                Change::None
            }
        }
        (true, Seen::Ok) => {
            if settled {
                Change::Finish
            } else {
                Change::None
            }
        }
        (true, Seen::Absent) => Change::Finish,
        (_, _) => Change::None,
    }
}

/// An outage belongs to the reporter. It begins after lasting silence and ends once the
/// reporter has been back for the settle time.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn outage(active: bool, silent: bool, lasted: bool, settled: bool) -> Change {
    change(active, if silent {
        Seen::Unknown
    } else {
        Seen::Ok
    }, lasted, settled)
}

/// Whether an occurrence has an owner: the session its reporter's check file names, unless that
/// session is unknown to the workspace, is gone, or is main.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn owner(named: bool, known: bool, gone: bool, main: bool) -> bool {
    ((named && known) && !gone) && !main
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Telling {
    Nothing,
    Owner,
    Main,
}

/// Tell an eligible owner first. Only a check with an explicit fallback can reach main.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn tell(active: bool, told: bool, owned: bool, fallback: bool) -> Telling {
    if !active || told {
        Telling::Nothing
    } else if owned {
        Telling::Owner
    } else if fallback {
        Telling::Main
    } else {
        Telling::Nothing
    }
}

/// The controller tells main once about an open reporter outage.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn tell_outage(active: bool, told: bool) -> Telling {
    if !active || told {
        Telling::Nothing
    } else {
        Telling::Main
    }
}

/// Where an open occurrence stands: an owner was told, main was told, or nobody yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Owner,
    Main,
    Waiting,
}

/// Where an open occurrence stands, from whether its post exists and whether that post went to
/// a conversation whose target is main. A post anywhere else went to an owner.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn placed(told: bool, to_main: bool) -> Placement {
    if !told {
        Placement::Waiting
    } else if to_main {
        Placement::Main
    } else {
        Placement::Owner
    }
}

/// What the board says beside an open occurrence; an owner's name follows the owner label.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn label(is_outage: bool, x: Placement) -> String {
    match x {
        Placement::Owner => "told".to_owned(),
        Placement::Main => {
            if is_outage {
                "reporter silent · raised to main".to_owned()
            } else {
                "no owner · raised to main".to_owned()
            }
        }
        Placement::Waiting => {
            if is_outage {
                "reporter silent · waiting".to_owned()
            } else {
                "nobody notified · waiting".to_owned()
            }
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PerfLevel {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unknown" => Self::Unknown,
            "Ok" => Self::Ok,
            "Warning" => Self::Warning,
            "Attention" => Self::Attention,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Ok => serde_json::json!(["Ok"]),
            Self::Warning => serde_json::json!(["Warning"]),
            Self::Attention => serde_json::json!(["Attention"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Seen {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Ok" => Self::Ok,
            "Attention" => Self::Attention,
            "Unknown" => Self::Unknown,
            "Silent" => Self::Silent,
            "Absent" => Self::Absent,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Ok => serde_json::json!(["Ok"]),
            Self::Attention => serde_json::json!(["Attention"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Silent => serde_json::json!(["Silent"]),
            Self::Absent => serde_json::json!(["Absent"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Cause {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Attention" => Self::Attention,
            "Unknown" => Self::Unknown,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Attention => serde_json::json!(["Attention"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Change {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "None" => Self::None,
            "Begin" => Self::Begin(crate::test_lean::Case::read(&value[1])),
            "Finish" => Self::Finish,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::None => serde_json::json!(["None"]),
            Self::Begin(a0) => serde_json::json!(["Begin", crate::test_lean::Case::show(a0)]),
            Self::Finish => serde_json::json!(["Finish"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Telling {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Nothing" => Self::Nothing,
            "Owner" => Self::Owner,
            "Main" => Self::Main,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Nothing => serde_json::json!(["Nothing"]),
            Self::Owner => serde_json::json!(["Owner"]),
            Self::Main => serde_json::json!(["Main"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Placement {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Owner" => Self::Owner,
            "Main" => Self::Main,
            "Waiting" => Self::Waiting,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Owner => serde_json::json!(["Owner"]),
            Self::Main => serde_json::json!(["Main"]),
            Self::Waiting => serde_json::json!(["Waiting"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "sample_limit" => sample_limit().show(),
        "sample_start" => sample_start(Case::read(&args[0])).show(),
        "budget_step" => budget_step(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "stale_seconds" => stale_seconds().show(),
        "healthy_age" => healthy_age(Case::read(&args[0])).show(),
        "perf_level_stored" => perf_level_stored(Case::read(&args[0])).show(),
        "aggregate_level" => aggregate_level(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "stale_age" => stale_age(Case::read(&args[0])).show(),
        "stale" => stale(Case::read(&args[0]), Case::read(&args[1])).show(),
        "default_unknown_seconds" => default_unknown_seconds().show(),
        "maximum_unknown_seconds" => maximum_unknown_seconds().show(),
        "default_settle_seconds" => default_settle_seconds().show(),
        "maximum_settle_seconds" => maximum_settle_seconds().show(),
        "count_days" => count_days().show(),
        "kept_days" => kept_days().show(),
        "kept_rows" => kept_rows().show(),
        "kept" => kept(Case::read(&args[0]), Case::read(&args[1])).show(),
        "valid_unknown_seconds" => valid_unknown_seconds(Case::read(&args[0])).show(),
        "valid_settle_seconds" => valid_settle_seconds(Case::read(&args[0])).show(),
        "settling" => settling(Case::read(&args[0]), Case::read(&args[1])).show(),
        "lasting" => lasting(Case::read(&args[0]), Case::read(&args[1])).show(),
        "cause_stored" => cause_stored(Case::read(&args[0])).show(),
        "change" => change(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "outage" => outage(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "owner" => owner(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "tell" => tell(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "tell_outage" => tell_outage(Case::read(&args[0]), Case::read(&args[1])).show(),
        "placed" => placed(Case::read(&args[0]), Case::read(&args[1])).show(),
        "label" => label(Case::read(&args[0]), Case::read(&args[1])).show(),
        _ => return None,
    })
}
