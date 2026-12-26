//! tutien's `/tutien`, taken from tutien 0.3.7 (`hooks/commands.ts` `tokens`
//! and `HELP`, and the `case` labels of `register.ts`, `more.ts` and
//! `features.ts`). Re-check the tables when the plugin changes.
//!
//! The classes and genders (`Kiếm Tu`, `Nữ`) hold spaces and non-ASCII
//! letters, so `register`, `appearance` and `reset confirm` cannot be typed
//! within the word set and are left out.
use super::*;

pub(super) const ROWS: &[Row] = rows! { Tutien;
    "tutien.status", Play, trk("Realm, progress and penalties"), "/tutien status", [], Inline;
    "tutien.top", Play, trk("Leaderboards"), "/tutien top", [], Inline;
    "tutien.history", Play, trk("14-day chart and weekly log"), "/tutien history", [], Inline;
    "tutien.streak", Play, trk("Cultivation streak and rewards"), "/tutien chuoi", [], Inline;
    "tutien.roots", Play, trk("Spirit roots"), "/tutien linh-can", [], Inline;
    "tutien.encounter", Play, trk("See today's encounter"), "/tutien ky-ngo", [], Inline;
    "tutien.encounter_pick", Play, trk("Choose an encounter path"), "/tutien ky-ngo {path}", [choice("path", &["a", "b"])], Inline;
    "tutien.techniques", Play, trk("Technique tree"), "/tutien cong-phap", [], Inline;
    "tutien.seclusion", Play, trk("Go into seclusion (days)"), "/tutien be-quan {days}", [number("days", 1, 14)], Inline;
    "tutien.seclusion_end", Play, trk("Leave seclusion"), "/tutien be-quan xuat-quan", [], Inline;
    "tutien.secret_realm", Play, trk("Join this month's secret realm"), "/tutien bicanh", [], Inline;
    "tutien.story", Play, trk("Read the story so far"), "/tutien truyen", [], Inline;
    "tutien.weekly_story", Play, trk("This week's story"), "/tutien truyen-tuan", [], Inline;
    "tutien.card", Play, trk("Character card"), "/tutien the", [], Inline;
    "tutien.market", Shop, trk("Open the market"), "/tutien cho", [], Inline;
    "tutien.library", Shop, trk("Treasures, pills and badges"), "/tutien thu-vien", [], Inline;
    "tutien.buy", Shop, trk("Buy an item"), "/tutien mua {item}", [word("item")], Inline;
    "tutien.equip", Shop, trk("Equip an item"), "/tutien trang-bi {item}", [word("item")], Inline;
    "tutien.craft", Shop, trk("Craft a pill"), "/tutien luyen-dan {pill}", [choice("pill", PILLS)], Inline;
    "tutien.take", Shop, trk("Take a pill"), "/tutien uong-dan {pill}", [choice("pill", PILLS)], Inline;
    "tutien.team", Social, trk("Team progress and events"), "/tutien team", [], Inline;
    "tutien.find", Social, trk("Look up a fellow cultivator"), "/tutien tim {name}", [word("name")], Inline;
    "tutien.debate", Social, trk("Debate a fellow cultivator"), "/tutien luan-dao {name}", [word("name")], Inline;
    "tutien.congratulate", Social, trk("Congratulate a breakthrough"), "/tutien chuc-mung {name}", [word("name")], Inline;
    "tutien.sect_war", Social, trk("Weekly sect war"), "/tutien tong-chien", [], Inline;
    "tutien.start", Settings, trk("Begin: story and character"), "/tutien start", [], PaneInteractive;
    "tutien.pane", Settings, trk("Open the character panel"), "/tutien pane", [], PaneInteractive;
    "tutien.setting", Settings, trk("Open Tu Tien settings"), "/tutien setting", [], PaneInteractive;
    "tutien.display", Settings, trk("How the character is drawn"), "/tutien hienthi {mode}",
        [choice("mode", &["image", "raster", "text"])], Inline;
    "tutien.persona", Settings, trk("Character personality"), "/tutien persona {persona}", [choice("persona", PERSONAS)], Inline;
    "tutien.persona_custom", Settings, trk("Describe a custom personality"), "/tutien persona tuy-chinh {text}", [prose("text")], Inline;
    "tutien.autoupdate", Settings, trk("Update Tu Tien when Claude Code opens"), "/tutien autoupdate {state}",
        [choice("state", ON_OFF)], Inline;
    "tutien.rename", Settings, trk("Rename your character"), "/tutien doi-ten {name}", [word("name")], Inline;
    "tutien.web", Settings, trk("Open the Tu Tien mini web page"), "/tutien web", [], HostDesktop;
    "tutien.help", Updates, trk("List every /tutien command"), "/tutien help", [], Inline;
    "tutien.update", Updates, trk("Update Tu Tien"), "/tutien update", [], Inline;
    "tutien.custom", Custom, trk("Type the rest of a /tutien command"), "/tutien {rest}", [custom()], Inline;
};

const PILLS: &[&str] = &["ho-the", "toc-tu", "thong-thien"];

/// `persona.ts` `PERSONAS` ids; `tuy-chinh` has its own prose row.
const PERSONAS: &[&str] = &[
    "lam-loi",
    "lanh-lung",
    "hien-lanh",
    "kieu-ngao",
    "luoi-bieng",
    "cuong-code",
    "triet-gia",
];

pub(super) const WORDS: Words = Words {
    // `persona tuy-chinh` sends its text to a model and keeps the lines it
    // writes, so the text shows first.
    confirm: &[
        "hinh",
        "luyen-dan",
        "mua",
        "persona tuy-chinh *",
        "uong-dan",
    ],
    destructive: &[
        // keep-sorted start
        "ban huy",
        "cong-phap tay-tuy",
        "dao-lu huy",
        "doi-phap-bao",
        "doi-ten",
        "reset",
        "su-do huy",
        "tong duoi",
        "tong roi",
        "update",
        // keep-sorted end
    ],
    excluded: &[
        // keep-sorted start
        "dang-nhap",
        "khoa-moi",
        // Prints the one-time code `dang-nhap` takes.
        "lien-ket",
        // keep-sorted end
    ],
    excluded_except: &[],
    host_desktop: &["web"],
    idle_only: &["update"],
    other_word_switches: false,
    prose: &["persona"],
    subcommands: &[
        // keep-sorted start
        "appearance",
        "autoupdate",
        "avatar",
        "bai-su",
        "ban",
        "batdau",
        "be-quan",
        "bicanh",
        "caidat",
        "card",
        "cho",
        "chuc-mung",
        "chuoi",
        "cong-phap",
        "congphap",
        "dang-nhap",
        "dang-nhap-xong",
        "dao-lu",
        "doi-phap-bao",
        "doi-ten",
        "h",
        "help",
        "hienthi",
        "hinh",
        "history",
        "khoa-moi",
        "ky-ngo",
        "kyngo",
        "lien-ket",
        "linh-can",
        "linhcan",
        "list",
        "luan-dao",
        "luandao",
        "luyen-dan",
        "mua",
        "nhan-do",
        "nhat-ky",
        "pane",
        "panel",
        "persona",
        "register",
        "reset",
        "s",
        "setting",
        "settings",
        "start",
        "status",
        "streak",
        "su-do",
        "t",
        "team",
        "ten",
        "the",
        "thu-vien",
        "tim",
        "tong",
        "tong-chien",
        "tongchien",
        "top",
        "trang-bi",
        "truyen",
        "truyen-tuan",
        "uong-dan",
        "update",
        "web",
        // keep-sorted end
    ],
};
