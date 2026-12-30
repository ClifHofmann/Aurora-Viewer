//! How soon and how surely a person's language is learned from casual chat
//! lines (`speaker.rs`), against whatlang on each line alone:
//! `cargo run -p aurora-translate --example speakers`.

use aurora_translate::Language::{self, *};
use aurora_translate::lang;
use aurora_translate::speaker::{Named, Speaker, in_known_language};

/// Made-up casual lines of one person each. The last three are outside the
/// viewer's languages: nothing should be learned.
const PEOPLE: &[(Option<Language>, &[&str])] = &[
    (
        Some(German),
        &[
            "hey na",
            "okay werde mir die mal anschauen",
            "jo bin gleich wieder da",
            "hab grad voll lag",
            "kannst du mir mal nen tp schicken",
            "danke dir",
            "gute nacht ihr lieben",
            "wer kommt mit zur party?",
        ],
    ),
    (
        Some(English),
        &[
            "hey hun",
            "brb gonna grab some food",
            "lol that was close",
            "can u send me a tp pls",
            "omg this sim is so laggy",
            "ty for the gift",
            "nite all, see ya tomorrow",
            "where did u get that dress",
        ],
    ),
    (
        Some(French),
        &[
            "coucou",
            "slt ça va ?",
            "mdr t'es tombé dans l'eau",
            "je reviens dans 5 min",
            "tu peux me tp stp",
            "merci bcp",
            "bonne nuit tout le monde",
            "elle est trop belle ta maison",
        ],
    ),
    (
        Some(Spanish),
        &[
            "hola guapa",
            "jaja que risa",
            "me mandas un tp porfa",
            "ahora vuelvo",
            "donde compraste ese vestido",
            "muchas gracias",
            "buenas noches a todos",
            "estoy perdida en esta sim",
        ],
    ),
    (
        Some(Portuguese),
        &[
            "oi tudo bem",
            "kkkk que engraçado",
            "me manda um tp por favor",
            "já volto",
            "onde você comprou esse vestido",
            "obrigada viu",
            "boa noite gente",
            "tá muito lotado aqui",
        ],
    ),
    (
        Some(Italian),
        &[
            "ciao bella",
            "ahah che ridere",
            "mi mandi un tp per favore",
            "torno subito",
            "dove hai preso quel vestito",
            "grazie mille",
            "buonanotte a tutti",
            "qui c'è troppo lag",
        ],
    ),
    (
        Some(Dutch),
        &[
            "hoi",
            "haha wat grappig",
            "kun je me een tp sturen",
            "ben zo terug",
            "waar heb je die jurk gekocht",
            "dank je wel",
            "welterusten allemaal",
            "het is hier zo druk",
        ],
    ),
    (
        Some(Danish),
        &[
            "hej med dig",
            "haha hvor sjovt",
            "kan du sende mig en tp",
            "er straks tilbage",
            "hvor har du købt den kjole",
            "mange tak",
            "godnat alle sammen",
            "der er så meget lag her",
        ],
    ),
    (
        Some(Polish),
        &[
            "hej",
            "haha ale śmieszne",
            "możesz mi wysłać tp",
            "zaraz wracam",
            "gdzie kupiłaś tę sukienkę",
            "dzięki wielkie",
            "dobranoc wszystkim",
            "ale tu laguje",
        ],
    ),
    (
        Some(Hungarian),
        &[
            "szia",
            "haha de vicces",
            "küldesz egy tp-t",
            "mindjárt jövök",
            "hol vetted azt a ruhát",
            "köszi szépen",
            "jó éjt mindenkinek",
            "nagyon laggol ez a sim",
        ],
    ),
    (
        Some(Turkish),
        &[
            "selam",
            "haha çok komik",
            "bana tp atar mısın",
            "hemen geliyorum",
            "o elbiseyi nereden aldın",
            "çok teşekkürler",
            "herkese iyi geceler",
            "burası çok kalabalık",
        ],
    ),
    (
        Some(Russian),
        &[
            "привет",
            "ахах смешно",
            "кинь тп пожалуйста",
            "скоро вернусь",
            "где ты купила это платье",
            "спасибо большое",
            "всем спокойной ночи",
            "тут так лагает",
        ],
    ),
    (
        Some(Ukrainian),
        &[
            "привіт",
            "ахах смішно",
            "кинь тп будь ласка",
            "зараз повернуся",
            "де ти купила цю сукню",
            "дуже дякую",
            "всім на добраніч",
            "тут так лагає",
        ],
    ),
    (Some(Japanese), &["こんばんは", "すごいね", "tpお願いします", "またね"]),
    (Some(Korean), &["안녕하세요", "너무 웃겨", "tp 보내주세요", "고마워요"]),
    (Some(Chinese), &["大家好", "太好笑了", "请发给我tp", "谢谢你"]),
    (
        None,
        &[
            "hej på dig",
            "haha vad roligt",
            "kan du skicka en tp till mig",
            "är strax tillbaka",
            "var har du köpt den klänningen",
            "tack så mycket",
            "god natt allihopa",
            "det är så mycket lagg här",
        ],
    ),
    (
        None,
        &[
            "hei på deg",
            "haha så morsomt",
            "kan du sende meg en tp",
            "er straks tilbake",
            "hvor har du kjøpt den kjolen",
            "tusen takk",
            "god natt alle sammen",
            "det er så mye lagg her",
        ],
    ),
    (
        None,
        &[
            "ahoj",
            "haha to je vtipné",
            "můžeš mi poslat tp",
            "hned jsem zpět",
            "kde jsi koupila ty šaty",
            "děkuji moc",
            "dobrou noc všem",
            "strašně to tu laguje",
        ],
    ),
    // others, with the grid's English words in their lines
    (
        Some(German),
        &[
            "omg das ist so cute",
            "wo ist denn der shop",
            "ich rezz das mal eben",
            "lag ist wieder horror heute",
        ],
    ),
    (
        Some(Spanish),
        &["jajaja no puedo", "que lag hay hoy", "vienes al club o que", "me encanta tu outfit"],
    ),
    (
        Some(Portuguese),
        &["kkkk para com isso", "vem pro club", "amei seu look", "que lag é esse gente"],
    ),
    (
        Some(Italian),
        &[
            "ma dai non ci credo",
            "vieni al club stasera",
            "adoro il tuo outfit",
            "oggi lagga tutto",
        ],
    ),
    (
        Some(French),
        &["ptdr j'y crois pas", "tu viens au club", "j'adore ta tenue", "ça lag grave ce soir"],
    ),
    (
        Some(English),
        &["u coming to the club", "love ur outfit", "sooo laggy tonight", "idk maybe later"],
    ),
    (
        Some(Danish),
        &[
            "det tror jeg ikke på",
            "kommer du i klubben",
            "jeg elsker dit tøj",
            "jeg er meget træt nu",
        ],
    ),
    (
        None,
        &[
            "det tror jeg ikke noe på",
            "kommer du på klubben",
            "jeg elsker klærne dine",
            "jeg er veldig sliten nå",
        ],
    ),
    // written after the word lists of `words.rs`, to check them
    (
        Some(German),
        &[
            "moin",
            "na wie war dein tag",
            "muss morgen früh raus",
            "cool sieht echt super aus",
            "bis später dann",
        ],
    ),
    (
        Some(English),
        &[
            "heyyy",
            "how was ur day",
            "gotta get up early",
            "looks awesome",
            "catch ya later then",
        ],
    ),
    (
        Some(French),
        &[
            "yo",
            "t'as passé une bonne journée",
            "je dois me lever tôt",
            "franchement c'est joli",
            "à plus tard",
        ],
    ),
    (
        Some(Spanish),
        &[
            "buenas",
            "que tal tu dia",
            "me tengo que levantar temprano",
            "te queda genial",
            "nos vemos luego",
        ],
    ),
    (
        Some(Portuguese),
        &[
            "e aí",
            "como foi seu dia",
            "preciso acordar cedo",
            "ficou lindo em você",
            "até mais tarde",
        ],
    ),
    (
        Some(Italian),
        &[
            "ehi",
            "com'è andata la giornata",
            "devo svegliarmi presto",
            "ti sta benissimo",
            "a dopo allora",
        ],
    ),
    (
        Some(Dutch),
        &[
            "heey",
            "hoe was je dag",
            "moet morgen vroeg op",
            "ziet er echt gaaf uit",
            "tot straks dan",
        ],
    ),
    (
        Some(Danish),
        &[
            "halløj",
            "hvordan var din dag",
            "jeg skal tidligt op",
            "det ser virkelig flot ud",
            "vi ses senere",
        ],
    ),
    (
        Some(Polish),
        &[
            "siema",
            "jak minął dzień",
            "muszę wcześnie wstać",
            "super wyglądasz",
            "to do później",
        ],
    ),
    (
        Some(Hungarian),
        &[
            "helló",
            "milyen napod volt",
            "korán kell kelnem",
            "nagyon jól áll neked",
            "akkor később",
        ],
    ),
    (
        Some(Turkish),
        &[
            "naber",
            "günün nasıl geçti",
            "erken kalkmam lazım",
            "sana çok yakışmış",
            "sonra görüşürüz",
        ],
    ),
    (
        Some(Russian),
        &[
            "ку",
            "как прошел день",
            "мне рано вставать",
            "классно выглядишь",
            "ладно до встречи",
        ],
    ),
    (
        Some(Ukrainian),
        &["хай", "як минув день", "мені рано вставати", "гарно виглядаєш", "добре до зустрічі"],
    ),
    (
        None,
        &[
            "tjena",
            "hur var din dag",
            "måste upp tidigt",
            "det ser riktigt snyggt ut",
            "vi ses senare",
        ],
    ),
    (
        None,
        &[
            "heisann",
            "hvordan var dagen din",
            "jeg må tidlig opp",
            "det ser kjempefint ut",
            "vi sees senere",
        ],
    ),
    (
        None,
        &["čau", "jaký jsi měl den", "musím brzo vstávat", "moc ti to sluší", "tak zatím"],
    ),
    (
        None,
        &[
            "moi",
            "miten päivä meni",
            "pitää herätä aikaisin",
            "näyttää tosi hyvältä",
            "nähdään myöhemmin",
        ],
    ),
    (
        None,
        &[
            "salut",
            "cum a fost ziua ta",
            "trebuie să mă trezesc devreme",
            "arată foarte bine",
            "ne vedem mai târziu",
        ],
    ),
    // written after the last change of the rules
    (
        Some(German),
        &[
            "hihi",
            "warst du schon im neuen laden",
            "find ich voll schön dort",
            "bringst du noch jemand mit",
        ],
    ),
    (
        Some(English),
        &[
            "hehe",
            "been to the new store yet",
            "its so pretty over there",
            "are you bringing anyone",
        ],
    ),
    (
        Some(French),
        &[
            "hihi",
            "t'as vu le nouveau magasin",
            "c'est super joli là-bas",
            "tu ramènes quelqu'un",
        ],
    ),
    (
        Some(Spanish),
        &["jeje", "ya fuiste a la tienda nueva", "es super bonita", "traes a alguien"],
    ),
    (
        Some(Portuguese),
        &["hehe", "já foi na loja nova", "lá é lindo demais", "vai trazer alguém"],
    ),
    (
        Some(Italian),
        &["eheh", "sei stato nel negozio nuovo", "è bellissimo lì", "porti qualcuno"],
    ),
    (
        Some(Dutch),
        &[
            "hihi",
            "ben je al in de nieuwe winkel geweest",
            "vind het daar zo mooi",
            "neem je iemand mee",
        ],
    ),
    (
        Some(Danish),
        &[
            "hihi",
            "har du været i den nye butik",
            "der er så smukt derovre",
            "tager du nogen med",
        ],
    ),
    (
        Some(Polish),
        &["hihi", "byłaś już w nowym sklepie", "tam jest tak ładnie", "zabierasz kogoś"],
    ),
    (
        Some(Hungarian),
        &["hihi", "voltál már az új boltban", "olyan szép ott", "hozol valakit"],
    ),
    (
        Some(Turkish),
        &["hihi", "yeni mağazaya gittin mi", "orası çok güzel", "birini getiriyor musun"],
    ),
    (
        None,
        &[
            "hihi",
            "har du vært i den nye butikken",
            "det er så pent der borte",
            "tar du med noen",
        ],
    ),
    (
        None,
        &[
            "hihi",
            "har du varit i den nya butiken",
            "det är så fint där borta",
            "tar du med någon",
        ],
    ),
    (
        None,
        &["hihi", "ai fost la magazinul nou", "e foarte frumos acolo", "aduci pe cineva"],
    ),
    (None, &["hihi", "has anat a la botiga nova", "és molt bonic allà", "portes algú"]),
];

fn main() {
    // with AURORA_TRANSLATE_MODEL: the model's own answer, on three lines
    if let Some(model) = std::env::var_os("AURORA_TRANSLATE_MODEL") {
        let mut engine = aurora_translate::Engine::load(std::path::Path::new(&model), None).expect("the model loads");
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(aurora_translate::threads::count())
            .build()
            .expect("threads");
        let mut right = 0;
        for (expected, lines) in PEOPLE {
            // (the last three: the first ones are greetings)
            let text = lines[lines.len() - 3..].join("\n");
            let start = std::time::Instant::now();
            let answer = pool
                .install(|| engine.name_language(&text, &|| true))
                .expect("an answer")
                .unwrap_or_default();
            let ok = Named::read(&answer) == expected.map_or(Named::Other, Named::Ours);
            right += usize::from(ok);
            println!(
                "{}: {answer:?} {} ({} ms)",
                expected.map_or("other", Language::code),
                if ok { "ok" } else { "WRONG" },
                start.elapsed().as_millis()
            );
        }
        println!("right: {right}/{}", PEOPLE.len());
        return;
    }
    println!("| person | lines right alone (best guess) | sure alone (0.8) | learned at line | changes |");
    println!("|---|---|---|---|---|");
    for (expected, lines) in PEOPLE {
        let mut speaker = Speaker::default();
        let (mut guess, mut sure) = (0, 0);
        let mut learned = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            guess += usize::from(expected.is_some_and(|e| lang::leans_to(line, e)));
            sure += usize::from(expected.is_some() && lang::confident(line) == *expected);
            if let Some(language) = speaker.hear(line) {
                learned.push(format!("{}: {}", n + 1, language.code()));
            }
        }
        println!(
            "| {} | {guess}/{len} | {sure}/{len} | {} | {} {} |",
            expected.map_or("other", Language::code),
            learned.first().map_or("-", String::as_str),
            learned.iter().skip(1).cloned().collect::<Vec<_>>().join(", "),
            match speaker.language() {
                said if said == *expected => "ok",
                None => "not said",
                Some(_) => "WRONG",
            },
            len = lines.len(),
        );
        // the pool as it grows
        let pooled: Vec<String> = (1..=lines.len())
            .map(|n| {
                let text = lines[..n].join("\n");
                lang::detect_among(&text, &Language::ALL).map_or("-".into(), |d| format!("{} {:.2}", d.code, d.confidence))
            })
            .collect();
        eprintln!("{}: {}", expected.map_or("other", Language::code), pooled.join(" | "));
    }
    short_lines();
}

/// The lines whatlang is not sure of, read as those of a person known to
/// write each language: how many of their own are left alone, and how many of
/// the others' are too.
fn short_lines() {
    type Rule = fn(&str, Language) -> bool;
    let rules: [(&str, Rule); 2] = [("best guess", lang::leans_to), ("known language", in_known_language)];
    println!("\n| short line is in the writer's language by | own lines | other languages' |");
    println!("|---|---|---|");
    for (name, rule) in rules {
        let (mut own, mut other) = ([0, 0], [0, 0]);
        for known in Language::ALL.into_iter().filter(|&k| PEOPLE.iter().any(|(l, _)| *l == Some(k))) {
            for (language, lines) in PEOPLE {
                for line in lines
                    .iter()
                    .filter(|l| lang::has_translatable_text(l) && lang::confident(l).is_none())
                {
                    let count = if *language == Some(known) { &mut own } else { &mut other };
                    count[0] += usize::from(rule(line, known));
                    count[1] += 1;
                }
            }
        }
        println!("| {name} | {}/{} | {}/{} |", own[0], own[1], other[0], other[1]);
    }
}
