//! Variables dynamiques Postman \`$random*\` : table complète, générateur
//! pseudo-aléatoire injecté et données embarquées (aucun accès réseau).

use std::time::{SystemTime, UNIX_EPOCH};

/// Générateur déterministe splitmix64 ; une graine fixe rend les tests reproductibles.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

/// Graine différente à chaque appel, même à la même nanoseconde (aléa du
/// système, celui des tables de hachage de la bibliothèque standard).
pub fn seed() -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new().hash_one(0_u8)
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }

    fn range(&mut self, min: u64, max: u64) -> u64 {
        min + self.below(max.saturating_sub(min) + 1)
    }
}

/// Noms dynamiques de Postman (liste officielle, v11).
pub const NAMES: &[&str] = &[
    "$guid",
    "$isoTimestamp",
    "$randomAbbreviation",
    "$randomAbstractImage",
    "$randomAdjective",
    "$randomAlphaNumeric",
    "$randomAnimalsImage",
    "$randomAvatarImage",
    "$randomBankAccount",
    "$randomBankAccountBic",
    "$randomBankAccountIban",
    "$randomBankAccountName",
    "$randomBitcoin",
    "$randomBoolean",
    "$randomBs",
    "$randomBsAdjective",
    "$randomBsBuzz",
    "$randomBsNoun",
    "$randomBusinessImage",
    "$randomCatchPhrase",
    "$randomCatchPhraseAdjective",
    "$randomCatchPhraseDescriptor",
    "$randomCatchPhraseNoun",
    "$randomCatsImage",
    "$randomCity",
    "$randomCityImage",
    "$randomColor",
    "$randomCommonFileExt",
    "$randomCommonFileName",
    "$randomCommonFileType",
    "$randomCompanyName",
    "$randomCompanySuffix",
    "$randomCountry",
    "$randomCountryCode",
    "$randomCreditCardMask",
    "$randomCurrencyCode",
    "$randomCurrencyName",
    "$randomCurrencySymbol",
    "$randomDatabaseCollation",
    "$randomDatabaseColumn",
    "$randomDatabaseEngine",
    "$randomDatabaseType",
    "$randomDateFuture",
    "$randomDatePast",
    "$randomDateRecent",
    "$randomDepartment",
    "$randomDirectoryPath",
    "$randomDomainName",
    "$randomDomainSuffix",
    "$randomDomainWord",
    "$randomEmail",
    "$randomExampleEmail",
    "$randomFashionImage",
    "$randomFileExt",
    "$randomFileName",
    "$randomFilePath",
    "$randomFileType",
    "$randomFirstName",
    "$randomFoodImage",
    "$randomFullName",
    "$randomHexColor",
    "$randomImageDataUri",
    "$randomImageUrl",
    "$randomIngverb",
    "$randomInt",
    "$randomIP",
    "$randomIPV6",
    "$randomJobArea",
    "$randomJobDescriptor",
    "$randomJobTitle",
    "$randomJobType",
    "$randomLastName",
    "$randomLatitude",
    "$randomLocale",
    "$randomLongitude",
    "$randomLoremLines",
    "$randomLoremParagraph",
    "$randomLoremParagraphs",
    "$randomLoremSentence",
    "$randomLoremSentences",
    "$randomLoremSlug",
    "$randomLoremText",
    "$randomLoremWord",
    "$randomLoremWords",
    "$randomMACAddress",
    "$randomMimeType",
    "$randomMonth",
    "$randomNamePrefix",
    "$randomNameSuffix",
    "$randomNatureImage",
    "$randomNightlifeImage",
    "$randomNoun",
    "$randomPassword",
    "$randomPeopleImage",
    "$randomPhoneNumber",
    "$randomPhoneNumberExt",
    "$randomPhrase",
    "$randomPrice",
    "$randomProduct",
    "$randomProductAdjective",
    "$randomProductMaterial",
    "$randomProductName",
    "$randomProtocol",
    "$randomSemver",
    "$randomSportsImage",
    "$randomStreetAddress",
    "$randomStreetName",
    "$randomTransactionType",
    "$randomTransportImage",
    "$randomUrl",
    "$randomUserAgent",
    "$randomUserName",
    "$randomUUID",
    "$randomVerb",
    "$randomWeekday",
    "$randomWord",
    "$randomWords",
    "$timestamp",
];

/// Vrai si \`name\` est une variable dynamique Postman connue.
pub fn is_dynamic(name: &str) -> bool {
    NAMES.contains(&name) || random_int(name).is_some()
}

/// Bornes de `$randomInt min max` (fichiers `.http`), la seconde exclue.
fn random_int(name: &str) -> Option<(i64, i64)> {
    let mut parts = name.strip_prefix("$randomInt ")?.split_whitespace();
    let (min, max) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    (parts.next().is_none() && min < max).then_some((min, max))
}

macro_rules! data {
    ($name:literal) => {
        include_str!(concat!("data/", $name, ".txt"))
    };
}

fn lines(src: &'static str) -> Vec<&'static str> {
    src.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect()
}

fn pick(src: &'static str, rng: &mut Rng) -> &'static str {
    let items = lines(src);
    items[rng.below(items.len() as u64) as usize]
}

fn pick_in<'a>(items: &'a [&'a str], rng: &mut Rng) -> &'a str {
    items[rng.below(items.len() as u64) as usize]
}

fn pick_index(src: &'static str, rng: &mut Rng) -> usize {
    let count = lines(src).len() as u64;
    rng.below(count.max(1)) as usize
}

fn nth(src: &'static str, index: usize) -> &'static str {
    lines(src).get(index).copied().unwrap_or("")
}

fn digits(rng: &mut Rng, count: usize) -> String {
    (0..count)
        .map(|_| char::from(b'0' + rng.below(10) as u8))
        .collect()
}

fn letters_upper(rng: &mut Rng, count: usize) -> String {
    (0..count)
        .map(|_| char::from(b'A' + rng.below(26) as u8))
        .collect()
}

fn alnum_upper(rng: &mut Rng, count: usize) -> String {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    (0..count)
        .map(|_| char::from(SET[rng.below(SET.len() as u64) as usize]))
        .collect()
}

fn hex_lower(rng: &mut Rng, count: usize) -> String {
    const SET: &[u8] = b"0123456789abcdef";
    (0..count)
        .map(|_| char::from(SET[rng.below(16) as usize]))
        .collect()
}

fn pick_char(rng: &mut Rng, set: &str) -> char {
    let all: Vec<char> = set.chars().collect();
    all[rng.below(all.len() as u64) as usize]
}

fn uuid(rng: &mut Rng) -> String {
    let a = rng.next_u64() as u32;
    let b = rng.next_u64() as u16;
    let c = (rng.next_u64() as u16 & 0x0fff) | 0x4000;
    let d = (rng.next_u64() as u16 & 0x3fff) | 0x8000;
    let e = rng.next_u64() & 0xffff_ffff_ffff;
    format!("{a:08x}-{b:04x}-{c:04x}-{d:04x}-{e:012x}")
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Découpage civil d'un nombre de jours depuis l'époque Unix (Hinnant).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn date_parts(secs: i64) -> (i64, u32, u32, u32, u32, u32, usize) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let (y, m, d) = civil_from_days(days);
    let weekday = (days + 4).rem_euclid(7) as usize;
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60, weekday)
}

pub fn iso_timestamp(secs: i64) -> String {
    let (y, m, d, hh, mm, ss, _) = date_parts(secs);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Format \`Date.prototype.toString\` de JavaScript, en UTC.
fn js_date(secs: i64) -> String {
    let (y, m, d, hh, mm, ss, weekday) = date_parts(secs);
    format!(
        "{} {} {:02} {} {:02}:{:02}:{:02} GMT+0000 (UTC)",
        nth(data!("weekday_short"), weekday),
        nth(data!("month_short"), (m - 1) as usize),
        d,
        y,
        hh,
        mm,
        ss
    )
}

fn words(rng: &mut Rng, min: usize, max: usize) -> Vec<&'static str> {
    let count = rng.range(min as u64, max as u64) as usize;
    (0..count).map(|_| pick(data!("words"), rng)).collect()
}

fn sentence(rng: &mut Rng) -> String {
    let joined = words(rng, 3, 8).join(" ");
    let mut chars = joined.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn domain_word(rng: &mut Rng) -> String {
    pick(data!("last_names"), rng).to_lowercase()
}

fn domain_name(rng: &mut Rng) -> String {
    format!(
        "{}.{}",
        domain_word(rng),
        pick(data!("domain_suffixes"), rng)
    )
}

fn username(rng: &mut Rng) -> String {
    format!(
        "{}.{}{}",
        pick(data!("first_names"), rng).to_lowercase(),
        pick(data!("last_names"), rng).to_lowercase(),
        digits(rng, 2)
    )
}

fn image_url(rng: &mut Rng, category: &'static str) -> String {
    format!(
        "https://loremflickr.com/640/480/{category}?lock={}",
        rng.below(100_000)
    )
}

fn svg_data_uri(rng: &mut Rng) -> String {
    let color = hex_lower(rng, 6);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#{color}"/></svg>"##
    );
    let mut escaped = String::new();
    for byte in svg.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            escaped.push(byte as char);
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("data:image/svg+xml;charset=UTF-8,{escaped}")
}

/// Produit la valeur d'une variable dynamique, ou \`None\` si le nom est inconnu.
pub fn generate(name: &str, rng: &mut Rng) -> Option<String> {
    if let Some((min, max)) = random_int(name) {
        let span = u64::try_from(i128::from(max) - i128::from(min)).unwrap_or(u64::MAX);
        return Some((i128::from(min) + i128::from(rng.below(span))).to_string());
    }
    let now = now_secs();
    let value = match name {
        "$guid" | "$randomUUID" => uuid(rng),
        "$timestamp" => now.to_string(),
        "$isoTimestamp" => iso_timestamp(now),
        "$randomAlphaNumeric" => pick_char(
            rng,
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
        )
        .to_string(),
        "$randomBoolean" => pick_in(&["true", "false"], rng).to_owned(),
        "$randomInt" => rng.below(1001).to_string(),
        "$randomColor" => pick(data!("color_names"), rng).to_owned(),
        "$randomHexColor" => format!("#{}", hex_lower(rng, 6)),
        "$randomAbbreviation" => {
            let count = rng.range(2, 4) as usize;
            letters_upper(rng, count)
        }
        "$randomIP" => format!(
            "{}.{}.{}.{}",
            rng.range(1, 254),
            rng.range(0, 255),
            rng.range(0, 255),
            rng.range(1, 254)
        ),
        "$randomIPV6" => (0..8)
            .map(|_| format!("{:04x}", rng.below(65_536)))
            .collect::<Vec<_>>()
            .join(":"),
        "$randomMACAddress" => (0..6)
            .map(|_| format!("{:02x}", rng.below(256)))
            .collect::<Vec<_>>()
            .join(":"),
        "$randomPassword" => (0..12)
            .map(|_| {
                pick_char(
                    rng,
                    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!@#$%^&*",
                )
            })
            .collect(),
        "$randomLocale" => pick(data!("locales"), rng).to_owned(),
        "$randomUserAgent" => pick(data!("user_agents"), rng).to_owned(),
        "$randomProtocol" => pick_in(&["http", "https"], rng).to_owned(),
        "$randomSemver" => format!("{}.{}.{}", rng.below(10), rng.below(10), rng.below(10)),
        "$randomAdjective" => pick(data!("adjectives"), rng).to_owned(),
        "$randomNoun" => pick(data!("nouns"), rng).to_owned(),
        "$randomVerb" => pick(data!("verbs"), rng).to_owned(),
        "$randomIngverb" => pick(data!("ing_verbs"), rng).to_owned(),
        "$randomWord" => pick(data!("words"), rng).to_owned(),
        "$randomWords" => words(rng, 2, 4).join(" "),
        "$randomPhrase" => sentence(rng),
        "$randomLoremWord" => pick(data!("words"), rng).to_owned(),
        "$randomLoremWords" => words(rng, 2, 5).join(" "),
        "$randomLoremSentence" => sentence(rng),
        "$randomLoremSentences" => (0..rng.range(2, 4))
            .map(|_| sentence(rng))
            .collect::<Vec<_>>()
            .join(" "),
        "$randomLoremParagraph" => (0..rng.range(3, 6))
            .map(|_| sentence(rng))
            .collect::<Vec<_>>()
            .join(" "),
        "$randomLoremParagraphs" => (0..rng.range(2, 4))
            .map(|_| {
                (0..rng.range(3, 6))
                    .map(|_| sentence(rng))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
        "$randomLoremText" => words(rng, 4, 12).join(" "),
        "$randomLoremLines" => (0..rng.range(2, 4))
            .map(|_| sentence(rng))
            .collect::<Vec<_>>()
            .join("\n"),
        "$randomLoremSlug" => words(rng, 3, 4).join("-"),
        "$randomDepartment" => pick(data!("departments"), rng).to_owned(),
        "$randomPrice" => format!("{:.2}", rng.below(100_001) as f64 / 100.0),
        "$randomFirstName" => pick(data!("first_names"), rng).to_owned(),
        "$randomLastName" => pick(data!("last_names"), rng).to_owned(),
        "$randomFullName" => format!(
            "{} {}",
            pick(data!("first_names"), rng),
            pick(data!("last_names"), rng)
        ),
        "$randomNamePrefix" => pick(data!("name_prefixes"), rng).to_owned(),
        "$randomNameSuffix" => pick(data!("name_suffixes"), rng).to_owned(),
        "$randomUserName" => username(rng),
        "$randomEmail" => format!("{}@{}", username(rng), domain_name(rng)),
        "$randomExampleEmail" => format!("{}@example.com", username(rng)),
        "$randomDomainName" => domain_name(rng),
        "$randomDomainSuffix" => pick(data!("domain_suffixes"), rng).to_owned(),
        "$randomDomainWord" => domain_word(rng),
        "$randomUrl" => format!(
            "{}://{}/{}",
            pick_in(&["http", "https"], rng),
            domain_name(rng),
            words(rng, 1, 2).join("-")
        ),
        "$randomCity" => pick(data!("cities"), rng).to_owned(),
        "$randomStreetName" => pick(data!("street_names"), rng).to_owned(),
        "$randomStreetAddress" => {
            format!(
                "{} {}",
                rng.range(1, 9999),
                pick(data!("street_names"), rng)
            )
        }
        "$randomCountry" => pick(data!("countries"), rng).to_owned(),
        "$randomCountryCode" => pick(data!("country_codes"), rng).to_owned(),
        "$randomLatitude" => format!("{:.4}", rng.below(1_800_001) as f64 / 10_000.0 - 90.0),
        "$randomLongitude" => format!("{:.4}", rng.below(3_600_001) as f64 / 10_000.0 - 180.0),
        "$randomPhoneNumber" => {
            format!("{}-{}-{}", digits(rng, 3), digits(rng, 3), digits(rng, 4))
        }
        "$randomPhoneNumberExt" => format!(
            "{}-{}-{}-{}",
            digits(rng, 2),
            digits(rng, 3),
            digits(rng, 3),
            digits(rng, 4)
        ),
        "$randomJobArea" => pick(data!("job_areas"), rng).to_owned(),
        "$randomJobDescriptor" => pick(data!("job_descriptors"), rng).to_owned(),
        "$randomJobTitle" => pick(data!("job_titles"), rng).to_owned(),
        "$randomJobType" => pick(data!("job_types"), rng).to_owned(),
        "$randomCompanyName" => format!(
            "{} {}",
            pick(data!("last_names"), rng),
            pick(data!("company_suffixes"), rng)
        ),
        "$randomCompanySuffix" => pick(data!("company_suffixes"), rng).to_owned(),
        "$randomBsAdjective" => pick(data!("bs_adjectives"), rng).to_owned(),
        "$randomBsBuzz" => pick(data!("bs_verbs"), rng).to_owned(),
        "$randomBsNoun" => pick(data!("bs_nouns"), rng).to_owned(),
        "$randomBs" => format!(
            "{} {} {}",
            pick(data!("bs_adjectives"), rng),
            pick(data!("bs_verbs"), rng),
            pick(data!("bs_nouns"), rng)
        ),
        "$randomCatchPhraseAdjective" => pick(data!("catch_adjectives"), rng).to_owned(),
        "$randomCatchPhraseDescriptor" => pick(data!("catch_descriptors"), rng).to_owned(),
        "$randomCatchPhraseNoun" => pick(data!("catch_nouns"), rng).to_owned(),
        "$randomCatchPhrase" => format!(
            "{} {} {}",
            pick(data!("catch_adjectives"), rng),
            pick(data!("catch_descriptors"), rng),
            pick(data!("catch_nouns"), rng)
        ),
        "$randomDatabaseColumn" => pick(data!("database_columns"), rng).to_owned(),
        "$randomDatabaseType" => pick(data!("database_types"), rng).to_owned(),
        "$randomDatabaseCollation" => pick(data!("database_collations"), rng).to_owned(),
        "$randomDatabaseEngine" => pick(data!("database_engines"), rng).to_owned(),
        "$randomDateFuture" => js_date(now + rng.range(1, 365 * 86_400) as i64),
        "$randomDatePast" => js_date(now - rng.range(1, 5 * 365 * 86_400) as i64),
        "$randomDateRecent" => js_date(now - rng.range(0, 30 * 86_400) as i64),
        "$randomWeekday" => pick(data!("weekdays"), rng).to_owned(),
        "$randomMonth" => pick(data!("months"), rng).to_owned(),
        "$randomFileType" => pick(data!("file_types"), rng).to_owned(),
        "$randomFileExt" => pick(data!("file_exts"), rng).to_owned(),
        "$randomCommonFileType" => {
            pick_in(&["application", "audio", "image", "text", "video"], rng).to_owned()
        }
        "$randomCommonFileExt" => pick(data!("common_file_exts"), rng).to_owned(),
        "$randomFileName" => format!(
            "{}_{}.{}",
            pick(data!("words"), rng),
            pick(data!("words"), rng),
            pick(data!("file_exts"), rng)
        ),
        "$randomCommonFileName" => format!(
            "{}_{}.{}",
            pick(data!("words"), rng),
            pick(data!("words"), rng),
            pick(data!("common_file_exts"), rng)
        ),
        "$randomFilePath" => {
            let file = format!(
                "{}_{}.{}",
                pick(data!("words"), rng),
                pick(data!("words"), rng),
                pick(data!("file_exts"), rng)
            );
            format!("{}/{}", pick(data!("directory_paths"), rng), file)
        }
        "$randomDirectoryPath" => pick(data!("directory_paths"), rng).to_owned(),
        "$randomMimeType" => pick(data!("mime_types"), rng).to_owned(),
        "$randomBankAccount" => {
            let count = rng.range(8, 12) as usize;
            digits(rng, count)
        }
        "$randomBankAccountName" => format!(
            "{} {} Account",
            pick(data!("adjectives"), rng),
            pick_in(&["Checking", "Savings", "Credit", "Investment"], rng)
        ),
        "$randomCreditCardMask" => digits(rng, 4),
        "$randomBankAccountBic" => format!(
            "{}{}{}",
            letters_upper(rng, 4),
            pick(data!("country_codes"), rng),
            alnum_upper(rng, 2)
        ),
        "$randomBankAccountIban" => format!(
            "{}{}{}",
            pick(data!("country_codes"), rng),
            digits(rng, 2),
            {
                let count = rng.range(11, 20) as usize;
                alnum_upper(rng, count)
            }
        ),
        "$randomTransactionType" => pick(data!("transaction_types"), rng).to_owned(),
        "$randomCurrencyCode" => {
            let index = pick_index(data!("currency_codes"), rng);
            nth(data!("currency_codes"), index).to_owned()
        }
        "$randomCurrencyName" => {
            let index = pick_index(data!("currency_names"), rng);
            nth(data!("currency_names"), index).to_owned()
        }
        "$randomCurrencySymbol" => {
            let index = pick_index(data!("currency_symbols"), rng);
            nth(data!("currency_symbols"), index).to_owned()
        }
        "$randomBitcoin" => {
            const ALPHABET: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
            let mut out = String::from(pick_in(&["1", "3"], rng));
            for _ in 0..rng.range(25, 33) {
                out.push(pick_char(rng, ALPHABET));
            }
            out
        }
        "$randomAvatarImage" => format!(
            "https://picsum.photos/seed/{}/128/128",
            pick(data!("words"), rng)
        ),
        "$randomImageUrl" => format!(
            "https://picsum.photos/640/480?random={}",
            rng.below(100_000)
        ),
        "$randomAbstractImage" => image_url(rng, "abstract"),
        "$randomAnimalsImage" => image_url(rng, "animals"),
        "$randomBusinessImage" => image_url(rng, "business"),
        "$randomCatsImage" => image_url(rng, "cats"),
        "$randomCityImage" => image_url(rng, "city"),
        "$randomFoodImage" => image_url(rng, "food"),
        "$randomNightlifeImage" => image_url(rng, "nightlife"),
        "$randomFashionImage" => image_url(rng, "fashion"),
        "$randomPeopleImage" => image_url(rng, "people"),
        "$randomNatureImage" => image_url(rng, "nature"),
        "$randomSportsImage" => image_url(rng, "sports"),
        "$randomTransportImage" => image_url(rng, "transport"),
        "$randomImageDataUri" => svg_data_uri(rng),
        "$randomProduct" => pick(data!("product_nouns"), rng).to_owned(),
        "$randomProductAdjective" => pick(data!("product_adjectives"), rng).to_owned(),
        "$randomProductMaterial" => pick(data!("product_materials"), rng).to_owned(),
        "$randomProductName" => format!(
            "{} {} {}",
            pick(data!("product_adjectives"), rng),
            pick(data!("product_materials"), rng),
            pick(data!("product_nouns"), rng)
        ),
        _ => return None,
    };
    Some(value)
}
