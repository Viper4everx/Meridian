//! The mock's starting messages and its pretend replies (test data, all
//! made up). Times are minutes before the first time Messages is used.

/// (conversation, author, minutes ago, text).
pub const START: &[(&str, &str, u64, &str)] = &[
    (
        "announcements",
        "dana",
        2880,
        "Welcome to the new desktop! Training sessions run all week in room 2B.",
    ),
    (
        "announcements",
        "itdesk",
        1440,
        "Planned maintenance on Saturday from 08:00 to 10:00. Save your work on Friday.",
    ),
    (
        "announcements",
        "grace",
        300,
        "The council newsletter is out. Thank you to everyone who contributed.",
    ),
    (
        "budget-team",
        "ravi",
        240,
        "Morning! The draft for Q3 is in the shared folder.",
    ),
    (
        "budget-team",
        "amina",
        230,
        "Thanks, I'll go through it before lunch.",
    ),
    (
        "budget-team",
        "sofia",
        45,
        "I added the transport figures to the sheet.",
    ),
    (
        "budget-team",
        "ravi",
        20,
        "Great. Can we meet at 3 to go over the totals?",
    ),
    (
        "project-atlas",
        "lena",
        600,
        "The new reporting dashboard is live on staging.",
    ),
    (
        "project-atlas",
        "amina",
        590,
        "Looks good. I'll share it with the team tomorrow.",
    ),
    (
        "budget-engineering",
        "tom",
        900,
        "We need the cost estimate for the server upgrade.",
    ),
    (
        "budget-engineering",
        "ravi",
        880,
        "I'll send it over this week.",
    ),
    (
        "partners",
        "partner",
        1500,
        "Attached is the revised proposal timeline.",
    ),
    (
        "partners",
        "grace",
        1490,
        "Thank you, Jordan. We'll review it on Monday.",
    ),
    (
        "dm-ravi",
        "ravi",
        15,
        "Do you have a minute to look at the totals before the meeting?",
    ),
    (
        "dm-lena",
        "lena",
        1200,
        "Thanks for the feedback on the dashboard!",
    ),
    ("dm-lena", "amina", 1190, "Any time."),
    (
        "dm-grace",
        "grace",
        2000,
        "Could you send me two lines about the budget for the newsletter?",
    ),
    ("dm-grace", "amina", 1980, "Sure, I'll write them today."),
];

/// Conversations left unread at the start (so the badge and counts show
/// something): the newest messages after these times stay unread.
/// (conversation, minutes ago marked read).
pub const READ_UNTIL: &[(&str, u64)] = &[("budget-team", 50), ("dm-ravi", 16)];

/// Short lines the made-up people answer with (pretend replies, D40).
pub const REPLIES: &[&str] = &[
    "Sounds good, thanks!",
    "Got it, I'll take a look.",
    "Sure, let's do that.",
    "Thanks! I'll get back to you shortly.",
    "Perfect, see you then.",
    "Makes sense to me.",
];

/// How people are shown at the start (Active or Away).
pub const AWAY: &[&str] = &["sofia", "tom", "omar", "partner", "dana"];
