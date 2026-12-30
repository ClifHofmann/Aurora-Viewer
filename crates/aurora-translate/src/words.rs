//! Everyday words that tell a language in casual chat, where whatlang's
//! letter statistics have too little text: Spanish from Portuguese, Danish
//! from Norwegian. A word used in several of these languages is listed under
//! each, and counts for less. The words are typed as in chat, with and
//! without their accents.

use crate::Language;

/// The languages' words; None: the neighbours outside our list, which must
/// not pass for one of ours.
#[rustfmt::skip]
const WORDS: [(Option<Language>, &str); 16] = [
    (Some(Language::English), "the you and is are what this that with have my your not it for can cant dont was just going im its so be we they he she how where when who why there here about would could thanks thank please good night morning hello see know think want need get got like love really some all of on at from but if me too tomorrow today later back"),
    (Some(Language::German), "ich du er wir ihr und ist bin bist sind das der die den dem ein eine einen nicht nich mit mir mich dir dich was wer wie wo warum wann hab habe hast hat haben kann kannst auch noch schon mal nur aber oder wenn dann für fuer auf aus bei von zu zum zur im sehr gut guten danke bitte ja nein hallo heute morgen abend nacht gleich wieder da hier jetzt alle euch mein meine dein deine war wird werde immer gerade grad doch halt eben mehr"),
    (Some(Language::French), "je tu il elle nous vous ils et est es suis sont le la les un une des du de pas ne que qui quoi avec pour dans sur mais ou où moi toi mon ma mes ton ta tes ça ca cest oui non merci bonjour bonsoir salut coucou bonne nuit soir demain très tres bien trop tout tous comment pourquoi quand ai as fait faire veux peux vais va viens on se ce cette plus aussi encore"),
    (Some(Language::Spanish), "yo tú él ella nosotros y es soy eres está esta estoy estas están el la los las un una de del que qué no sí si con para por pero muy bien gracias hola buenos buenas noches días dias tardes ahora mañana hoy donde dónde cuando cómo como quien me te se mi tu su lo le mas más también tambien porque tengo tienes tiene quiero quieres puedo puedes vamos voy vas hay aquí aqui jaja todo todos nada mucho muchas ese eso este esto fue ser hacer"),
    (Some(Language::Portuguese), "eu você voce vc ele ela nós e é sou são sao está esta estou tá ta to o a os as um uma de do da dos das que não nao sim com para pra pro por mas muito bem obrigado obrigada oi olá ola bom boa noite dia tarde agora amanhã hoje onde quando como quem me te se meu minha seu sua mais também tambem tem tenho quero pode posso vamos vou vai aqui tudo nada gente isso esse essa foi ser fazer já ja né kkk kkkk"),
    (Some(Language::Italian), "io tu lui lei noi e è sono sei siamo il lo la gli le un una di del della che non no sì si con per ma molto bene grazie ciao buongiorno buonasera notte sera giorno adesso ora domani oggi dove quando come chi mi ti ci vi mio mia tuo tua più piu anche perché perche ho hai ha hanno voglio vuoi posso puoi andiamo vado vieni qui qua tutto tutti niente questo questa quello quel sta sto fatto fare troppo"),
    (Some(Language::Dutch), "ik jij je hij zij wij we jullie en is ben bent zijn het de een niet met van voor maar of als dan wat wie waar hoe waarom wanneer heb hebt heeft hebben kan kun kunt ook nog al wel geen op in aan bij naar te heel erg goed dank bedankt hoi hallo goedemorgen goedenavond welterusten vandaag morgen avond nacht zo weer hier daar nu mijn jouw me mij dit dat die was wordt even gewoon leuk mooi iedereen alles veel"),
    (Some(Language::Danish), "jeg du han hun vi i og er en et den det ikke med af til for men hvis så hvad hvem hvor hvordan hvorfor hvornår har havde kan kun også nogle noget meget godt tak hej godmorgen godaften godnat dag aften nat nu her der min mit din dit mig dig sig os jer efter bare lige på være blive skal vil ville tilbage alle mange igen selvfølgelig rigtig kære købt tøj træt sjovt syntes synes ud op lidt virkelig flot"),
    (None, "jeg du han hun vi dere og er en et den det ikke ikkje med av til for men hvis så hva hvem hvor hvordan hvorfor når har hadde kan kun også noen noe mye veldig bra godt takk hei morgen kveld natt nå her der min mitt din ditt meg deg seg oss etter bare på være bli skal vil tilbake alle mange igjen selvfølgelig kjøpt klær sliten synes ganske litt kjempe ut opp virkelig"),
    (None, "jag du han hon vi ni och är en ett den det inte med av till för men om så vad vem var hur varför när har hade kan också några något mycket bra tack hej godmorgon god kväll natt nu här där min mitt din ditt mig dig sig oss er efter bara på vara bli ska vill tillbaka alla många igen köpt kläder trött tycker kul lite allihopa ja nej ut upp riktigt"),
    (Some(Language::Polish), "ja ty on ona my wy i jest jestem jesteś jestes są sa to ten ta te nie z ze do dla na w we ale lub jeśli jak co kto gdzie dlaczego kiedy mam masz ma mogę moge możesz mozesz też tez jeszcze już juz tylko bardzo dobrze dziękuję dziekuje dzięki dzieki proszę prosze cześć czesc hej dzień dobry dobranoc dzisiaj dziś jutro teraz tu tutaj tam mój moja twój twoja mnie mi ciebie ci się sie wszystko wszyscy wszystkim co tak zaraz chcę chce chodź fajne fajnie"),
    (None, "já ja ty on ona my vy a je jsem jsi jsou to ten ta te ne není neni z ze do pro na v ve ale nebo jestli jak co kdo kde proč kdy mám máš má můžu muzu můžeš muzes taky ještě jeste už uz jen velmi moc dobře dobre děkuji dekuji díky diky prosím prosim ahoj čau dobrý dobrou noc den dnes zítra teď ted tady tam můj moje tvůj mě mi tebe ti se si všechno všem hned chci pojď"),
    (Some(Language::Hungarian), "én te ő mi ti ők és vagyok vagy van vannak a az egy nem hogy ha de mert mit ki hol miért miert mikor hogyan is még meg már mar csak nagyon jó jo köszönöm koszonom köszi koszi kérem szia sziasztok helló reggelt napot estét éjt éjszakát ma holnap most itt ott nekem neked engem téged minden mindenki mindenkinek volt lesz lehet kell akarok tudok tudsz jövök megyek igen ez azt ezt"),
    (Some(Language::Turkish), "ben sen o biz siz ve bir bu şu su ne kim nerede neden niye nasıl nasil var yok değil degil için icin ile ama çok cok da de mi mı daha en iyi güzel guzel teşekkürler tesekkurler teşekkür sağol sagol lütfen lutfen merhaba selam günaydın gunaydin iyi akşamlar geceler gece bugün bugun yarın yarin şimdi simdi burada burası orada bana sana beni seni benim senin her herkese hepsi şey sey geliyorum evet hayır hayir tamam"),
    (Some(Language::Russian), "я ты он она мы вы и это не что как где кто почему когда есть с в на для но или если у меня тебя мне тебе мой моя твой очень хорошо спасибо пожалуйста привет здравствуйте добрый доброй день вечер ночи сегодня завтра сейчас здесь тут там все всем всё да нет уже еще ещё только тоже был была будет можно хочу могу скоро так"),
    (Some(Language::Ukrainian), "я ти він вона ми ви і й та це не що як де хто чому коли є з в у на для але або якщо мене тебе мені тобі мій моя твій дуже добре дякую будь ласка привіт вітаю добрий день вечір ніч сьогодні завтра зараз тут там все всі всім так ні вже ще тільки також був була буде можна хочу можу скоро"),
];

/// How much the words found must weigh, and how many times those of the next
/// language, to say one (`examples/speakers.rs`).
const ENOUGH: f32 = 2.5;
const AHEAD: f32 = 1.6;

/// What the words of a text say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    Ours(Language),
    /// One of the neighbours outside our list.
    Other,
    Unsure,
}

/// The language whose everyday words `text` uses, when enough of them do. A
/// word counts once.
pub fn said(text: &str) -> Said {
    let weights = weights(text);
    let mut order: Vec<usize> = (0..WORDS.len()).collect();
    order.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]));
    let (first, second) = (order[0], order[1]);
    if weights[first] < ENOUGH || weights[first] < weights[second] * AHEAD {
        return Said::Unsure;
    }
    WORDS[first].0.map_or(Said::Other, Said::Ours)
}

/// Whether `text` has an everyday word of `language`.
pub fn any_of(text: &str, language: Language) -> bool {
    let weights = weights(text);
    WORDS
        .iter()
        .zip(weights)
        .any(|((l, _), weight)| *l == Some(language) && weight > 0.0)
}

/// How much the everyday words of `language` weigh in `text`, and those of
/// the strongest other language.
pub fn against(text: &str, language: Language) -> (f32, f32) {
    let (mut own, mut other) = (0.0f32, 0.0f32);
    for ((l, _), weight) in WORDS.iter().zip(weights(text)) {
        let side = if *l == Some(language) { &mut own } else { &mut other };
        *side = side.max(weight);
    }
    (own, other)
}

/// How much each language's words weigh in `text`.
fn weights(text: &str) -> [f32; WORDS.len()] {
    let text = text.to_lowercase();
    let mut seen: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    seen.sort_unstable();
    seen.dedup();
    let mut weights = [0.0f32; WORDS.len()];
    for word in seen {
        let has = WORDS.each_ref().map(|(_, list)| list.split(' ').any(|w| w == word));
        let count = has.iter().filter(|h| **h).count() as f32;
        for (weight, _) in weights.iter_mut().zip(has).filter(|(_, h)| *h) {
            *weight += 1.0 / count;
        }
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_told_apart_by_their_words() {
        assert_eq!(said("ahora vuelvo, donde estas? muchas gracias"), Said::Ours(Language::Spanish));
        assert_eq!(said("já volto, onde você está? muito obrigada"), Said::Ours(Language::Portuguese));
        assert_eq!(said("hvad laver du nu? jeg er meget træt"), Said::Ours(Language::Danish));
        assert_eq!(said("hva gjør du nå? jeg er veldig sliten"), Said::Other);
        assert_eq!(said("vad gör du nu? jag är mycket trött"), Said::Other);
    }

    #[test]
    fn a_few_words_say_nothing() {
        assert_eq!(said("lol omg nice outfit"), Said::Unsure);
        assert_eq!(said("hola"), Said::Unsure);
        assert_eq!(said(""), Said::Unsure);
    }
}
