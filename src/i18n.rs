use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    System,
    English,
    Danish,
    Swedish,
}

impl Language {
    pub const ALL: [Language; 4] = [Language::System, Language::English, Language::Danish, Language::Swedish];

    pub fn name(self) -> &'static str {
        match self {
            Language::System => "System",
            Language::English => "English",
            Language::Danish => "Dansk",
            Language::Swedish => "Svenska",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(language: Language) {
    let language = match language {
        Language::System => system(),
        chosen => chosen,
    };
    let index = match language {
        Language::Danish => 1,
        Language::Swedish => 2,
        _ => 0,
    };
    CURRENT.store(index, Ordering::Relaxed);
}

pub fn system() -> Language {
    let code = system_code().unwrap_or_default().to_ascii_lowercase();
    match code.get(..2) {
        Some("da") => Language::Danish,
        Some("sv") => Language::Swedish,
        _ => Language::English,
    }
}

fn system_code() -> Option<String> {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var)
            && !value.is_empty()
            && value != "C"
            && value != "POSIX"
        {
            return Some(value);
        }
    }
    platform_code()
}

#[cfg(target_os = "macos")]
fn platform_code() -> Option<String> {
    let out = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    String::from_utf8(out.stdout).ok()
}

#[cfg(windows)]
fn platform_code() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKCU\Control Panel\International", "/v", "LocaleName"])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    text.split_whitespace().last().map(String::from)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_code() -> Option<String> {
    None
}

fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static TABLE: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| TEXTS.iter().map(|&(en, da, sv)| (en, (da, sv))).collect())
}

pub fn tr(english: &'static str) -> &'static str {
    match CURRENT.load(Ordering::Relaxed) {
        0 => english,
        language => table()
            .get(english)
            .map_or(english, |&(da, sv)| if language == 1 { da } else { sv }),
    }
}

pub fn trf(english: &'static str, values: &[(&str, &str)]) -> String {
    let mut text = tr(english).to_string();
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

const TEXTS: &[(&str, &str, &str)] = &[
    (
        " at commit {done} of {total}",
        " ved commit {done} af {total}",
        " vid commit {done} av {total}",
    ),
    (
        "({count} in older history)",
        "({count} i ældre historik)",
        "({count} i äldre historik)",
    ),
    (
        ", {count} more after this",
        ", {count} mere efter denne",
        ", {count} till efter denna",
    ),
    ("// WIP", "// I gang", "// Pågående"),
    (
        "1 conflicted file: open it, pick ours or theirs or edit it, then mark it resolved.",
        "1 fil med konflikt: åbn den, vælg vores eller deres eller ret den, og markér den som løst.",
        "1 fil med konflikt: öppna den, välj vår eller deras eller redigera den, och markera den som löst.",
    ),
    ("1 match", "1 resultat", "1 träff"),
    ("AI commit messages", "AI-commitbeskeder", "AI-commitmeddelanden"),
    ("API endpoint URL", "API-endpoint-URL", "API-endpoint-URL"),
    ("API key", "API-nøgle", "API-nyckel"),
    ("AUTHOR", "FORFATTER", "FÖRFATTARE"),
    ("Abort", "Afbryd", "Avbryt"),
    (
        "Abort the {action} and go back to where you started?",
        "Afbryd {action} og gå tilbage til, hvor du startede?",
        "Avbryt {action} och gå tillbaka dit du började?",
    ),
    ("Add remote", "Tilføj remote", "Lägg till remote"),
    ("Add remote…", "Tilføj remote…", "Lägg till remote…"),
    ("After", "Efter", "Efter"),
    (
        "After amending, rewording or rebasing commits that were already pushed",
        "Efter at have rettet, omformuleret eller rebaset commits, der allerede er pushet",
        "Efter att ha ändrat, omformulerat eller rebasat commits som redan är pushade",
    ),
    ("All files", "Alle filer", "Alla filer"),
    (
        "Already pushed. Saving rewrites this commit and {count} after it, so the branch then needs a force push.",
        "Allerede pushet. Når du gemmer, omskrives denne commit og {count} efter den, så grenen skal derefter force-pushes.",
        "Redan pushad. När du sparar skrivs denna commit och {count} efter den om, så grenen måste sedan force-pushas.",
    ),
    (
        "Already pushed. Saving rewrites this commit, so the branch then needs a force push.",
        "Allerede pushet. Når du gemmer, omskrives denne commit, så grenen skal derefter force-pushes.",
        "Redan pushad. När du sparar skrivs denna commit om, så grenen måste sedan force-pushas.",
    ),
    (
        "Already pushed: undoing it would rewrite history others may have.",
        "Allerede pushet: at fortryde ville omskrive historik, som andre kan have.",
        "Redan pushad: att ångra skulle skriva om historik som andra kan ha.",
    ),
    (
        "Also {key}+Plus, {key}+Minus and {key}+0 anywhere in the app.",
        "Også {key}+Plus, {key}+Minus og {key}+0 overalt i appen.",
        "Även {key}+Plus, {key}+Minus och {key}+0 var som helst i appen.",
    ),
    ("Amend", "Ret", "Ändra"),
    ("Amend commit", "Ret commit", "Ändra commit"),
    ("Applied oldest first", "Anvendes ældste først", "Tillämpas äldst först"),
    (
        "Applies the changes and leaves them staged",
        "Anvender ændringerne og lader dem stå som tilføjet",
        "Tillämpar ändringarna och lämnar dem tillagda",
    ),
    ("Apply", "Anvend", "Tillämpa"),
    (
        "Applying commits, {left} left",
        "Anvender commits, {left} tilbage",
        "Tillämpar commits, {left} kvar",
    ),
    ("Are you sure?", "Er du sikker?", "Är du säker?"),
    (
        "Asks GitHub for the latest release at most once a day. Nothing about you or your repositories is sent.",
        "Spørger GitHub om den nyeste udgivelse højst én gang om dagen. Intet om dig eller dine repositories sendes.",
        "Frågar GitHub efter den senaste versionen högst en gång om dagen. Inget om dig eller dina repon skickas.",
    ),
    ("Author", "Forfatter", "Författare"),
    ("Automatic", "Automatisk", "Automatisk"),
    ("BRANCH / TAG", "GREN / TAG", "GREN / TAGG"),
    ("Bad signature", "Ugyldig signatur", "Ogiltig signatur"),
    ("Before", "Før", "Före"),
    ("Binary file", "Binær fil", "Binär fil"),
    ("Binary file changed", "Binær fil ændret", "Binär fil ändrad"),
    ("Blame", "Blame", "Blame"),
    (
        "Blame at this commit",
        "Blame ved denne commit",
        "Blame vid denna commit",
    ),
    ("Blame of", "Blame af", "Blame för"),
    ("Browse for a folder…", "Vælg en mappe…", "Välj en mapp…"),
    ("Browse…", "Gennemse…", "Bläddra…"),
    ("COMMIT MESSAGE", "COMMITBESKED", "COMMITMEDDELANDE"),
    ("Cancel", "Annullér", "Avbryt"),
    (
        "Change the subject and description of this commit",
        "Ret emne og beskrivelse for denne commit",
        "Ändra rubrik och beskrivning för denna commit",
    ),
    (
        "Changes carried over while switching branches",
        "Ændringer taget med ved skift af gren",
        "Ändringar som följde med vid byte av gren",
    ),
    ("Changes from", "Ændringer fra", "Ändringar från"),
    ("Check again", "Tjek igen", "Kontrollera igen"),
    (
        "Check out a branch to edit its commits.",
        "Skift til en gren for at redigere dens commits.",
        "Byt till en gren för att redigera dess commits.",
    ),
    (
        "Check out a branch to push.",
        "Skift til en gren for at pushe.",
        "Byt till en gren för att pusha.",
    ),
    (
        "Check out a branch to rebase it.",
        "Skift til en gren for at rebase den.",
        "Byt till en gren för att rebasa den.",
    ),
    (
        "Check out the new branch",
        "Skift til den nye gren",
        "Byt till den nya grenen",
    ),
    (
        "Check out the recorded commit in every submodule",
        "Tjek den registrerede commit ud i alle undermoduler",
        "Checka ut den registrerade commiten i alla undermoduler",
    ),
    (
        "Check out the recorded commit in {path}? Uncommitted changes in it will be lost.",
        "Tjek den registrerede commit ud i {path}? Ændringer der ikke er committet, går tabt.",
        "Checka ut den registrerade commiten i {path}? Ändringar som inte är committade går förlorade.",
    ),
    (
        "Checked out on another commit than the one recorded here",
        "Står på en anden commit end den, der er registreret her",
        "Står på en annan commit än den som är registrerad här",
    ),
    ("Checkout", "Skift til", "Byt till"),
    (
        "Checkout this commit",
        "Skift til denne commit",
        "Byt till denna commit",
    ),
    ("Cherry-pick", "Cherry-pick", "Cherry-pick"),
    (
        "Cherry-pick without committing",
        "Cherry-pick uden at committe",
        "Cherry-picka utan att committa",
    ),
    (
        "Cherry-pick {count} commits",
        "Cherry-pick {count} commits",
        "Cherry-picka {count} commits",
    ),
    (
        "Cherry-pick {count} commits without committing",
        "Cherry-pick {count} commits uden at committe",
        "Cherry-picka {count} commits utan att committa",
    ),
    ("Choose", "Vælg", "Välj"),
    ("Clean up", "Ryd op", "Rensa"),
    ("Clean up branches", "Ryd op i grene", "Rensa grenar"),
    ("Clear", "Ryd", "Rensa"),
    ("Clear selection", "Ryd markering", "Rensa markering"),
    (
        "Click to see the commit in the sidebar",
        "Klik for at se commiten i sidepanelet",
        "Klicka för att se commiten i sidopanelen",
    ),
    (
        "Click to select this line, Shift-click to select a range",
        "Klik for at vælge denne linje, Shift-klik for at vælge et område",
        "Klicka för att välja raden, Skift-klicka för att välja ett intervall",
    ),
    ("Clone", "Klon", "Klona"),
    ("Clone repository", "Klon repository", "Klona repo"),
    ("Clone repository…", "Klon repository…", "Klona repo…"),
    ("Cloning {url}", "Kloner {url}", "Klonar {url}"),
    ("Close", "Luk", "Stäng"),
    ("Close  (Esc)", "Luk  (Esc)", "Stäng  (Esc)"),
    (
        "Close the diff, file view, search, dialog or selected commit",
        "Luk diff, filvisning, søgning, dialog eller valgt commit",
        "Stäng diff, filvy, sökning, dialog eller vald commit",
    ),
    ("Close the tab", "Luk fanen", "Stäng fliken"),
    ("Close tab", "Luk fane", "Stäng flik"),
    ("Close other tabs", "Luk andre faner", "Stäng övriga flikar"),
    ("Close all tabs", "Luk alle faner", "Stäng alla flikar"),
    (
        "Combined into the oldest one, keeping every message",
        "Samles i den ældste, og alle beskeder beholdes",
        "Slås ihop med den äldsta, och alla meddelanden behålls",
    ),
    ("Commit", "Commit", "Commit"),
    ("Commit 1 file", "Commit 1 fil", "Committa 1 fil"),
    ("Commit changes", "Commit ændringer", "Committa ändringar"),
    ("Commit message", "Commitbesked", "Commitmeddelande"),
    (
        "Commit or stash your changes before rebasing.",
        "Commit eller stash dine ændringer før rebase.",
        "Committa eller stasha dina ändringar innan du rebasar.",
    ),
    (
        "Commit the resolved changes and carry on.",
        "Commit de løste ændringer og fortsæt.",
        "Committa de lösta ändringarna och fortsätt.",
    ),
    ("Commit {count} files", "Commit {count} filer", "Committa {count} filer"),
    (
        "Compare these 2 commits",
        "Sammenlign disse 2 commits",
        "Jämför dessa 2 commits",
    ),
    (
        "Compare {head} with {branch}",
        "Sammenlign {head} med {branch}",
        "Jämför {head} med {branch}",
    ),
    (
        "Connected, but the endpoint has no model named \"{model}\". Pick one from the list.",
        "Forbundet, men endpointet har ingen model ved navn \"{model}\". Vælg en fra listen.",
        "Ansluten, men endpointen har ingen modell som heter \"{model}\". Välj en i listan.",
    ),
    (
        "Connected. The endpoint offers 1 model.",
        "Forbundet. Endpointet tilbyder 1 model.",
        "Ansluten. Endpointen erbjuder 1 modell.",
    ),
    (
        "Connected. The endpoint offers {count} models.",
        "Forbundet. Endpointet tilbyder {count} modeller.",
        "Ansluten. Endpointen erbjuder {count} modeller.",
    ),
    ("Continue", "Fortsæt", "Fortsätt"),
    ("Copy", "Kopiér", "Kopiera"),
    ("Copy commit hash", "Kopiér commit-hash", "Kopiera commit-hash"),
    ("Copy name", "Kopiér navn", "Kopiera namn"),
    ("Copy path", "Kopiér sti", "Kopiera sökväg"),
    (
        "Could not read the commit.",
        "Kunne ikke læse commiten.",
        "Kunde inte läsa commiten.",
    ),
    (
        "Could not run git: {error}",
        "Kunne ikke køre git: {error}",
        "Kunde inte köra git: {error}",
    ),
    (
        "Could not start the editor \"{program}\". Install it, make sure the command is on your PATH, or choose another editor in Settings.",
        "Kunne ikke starte editoren \"{program}\". Installér den, sørg for at kommandoen er i din PATH, eller vælg en anden editor i Indstillinger.",
        "Kunde inte starta redigeraren \"{program}\". Installera den, se till att kommandot finns i din PATH, eller välj en annan redigerare i Inställningar.",
    ),
    (
        "Could not start the terminal \"{program}\". Install it, make sure the command is on your PATH, or choose another terminal in Settings.",
        "Kunne ikke starte terminalen \"{program}\". Installér den, sørg for at kommandoen er i din PATH, eller vælg en anden terminal i Indstillinger.",
        "Kunde inte starta terminalen \"{program}\". Installera den, se till att kommandot finns i din PATH, eller välj en annan terminal i Inställningar.",
    ),
    (
        "Could not update .gitignore: {error}",
        "Kunne ikke opdatere .gitignore: {error}",
        "Kunde inte uppdatera .gitignore: {error}",
    ),
    (
        "Couldn't find the main branch: there is no origin/HEAD, main or master.",
        "Kunne ikke finde hovedgrenen: der er ingen origin/HEAD, main eller master.",
        "Hittade inte huvudgrenen: det finns ingen origin/HEAD, main eller master.",
    ),
    (
        "Create a branch from the current commit and check it out.",
        "Opret en gren fra den nuværende commit og skift til den.",
        "Skapa en gren från den aktuella commiten och byt till den.",
    ),
    (
        "Create a branch here to keep new commits.",
        "Opret en gren her for at beholde nye commits.",
        "Skapa en gren här för att behålla nya commits.",
    ),
    (
        "Create an empty Git repository in a folder.",
        "Opret et tomt Git-repository i en mappe.",
        "Skapa ett tomt Git-repo i en mapp.",
    ),
    ("Create branch", "Opret gren", "Skapa gren"),
    ("Create tag", "Opret tag", "Skapa tagg"),
    ("Ctrl+Enter", "Ctrl+Enter", "Ctrl+Enter"),
    ("Current branch", "Nuværende gren", "Aktuell gren"),
    ("DATE", "DATO", "DATUM"),
    ("Dark", "Mørkt", "Mörkt"),
    ("Date", "Dato", "Datum"),
    (
        "Delete branch {branch} from {remote}?",
        "Slet grenen {branch} fra {remote}?",
        "Ta bort grenen {branch} från {remote}?",
    ),
    (
        "Delete branch {branch}?",
        "Slet grenen {branch}?",
        "Ta bort grenen {branch}?",
    ),
    ("Delete from remote…", "Slet fra remote…", "Ta bort från remote…"),
    ("Delete from {remote}…", "Slet fra {remote}…", "Ta bort från {remote}…"),
    ("Delete submodule…", "Slet undermodul…", "Ta bort undermodul…"),
    (
        "Delete tag {tag} from {remote}? Your local tag is kept.",
        "Slet tagget {tag} fra {remote}? Dit lokale tag beholdes.",
        "Ta bort taggen {tag} från {remote}? Din lokala tagg behålls.",
    ),
    ("Delete tag {tag}?", "Slet tagget {tag}?", "Ta bort taggen {tag}?"),
    (
        "Delete the untracked file {path}?",
        "Slet den usporede fil {path}?",
        "Ta bort den ospårade filen {path}?",
    ),
    (
        "Delete these local branches, already merged into {base}:",
        "Slet disse lokale grene, der allerede er flettet ind i {base}:",
        "Ta bort de här lokala grenarna, som redan är sammanslagna med {base}:",
    ),
    (
        "Delete {stash}? Its changes will be lost.",
        "Slet {stash}? Ændringerne går tabt.",
        "Ta bort {stash}? Ändringarna går förlorade.",
    ),
    ("Delete {branch}…", "Slet {branch}…", "Ta bort {branch}…"),
    ("Delete…", "Slet…", "Ta bort…"),
    ("Description", "Beskrivelse", "Beskrivning"),
    ("Discard 1 line", "Kassér 1 linje", "Kasta 1 rad"),
    ("Discard all", "Kassér alt", "Kasta allt"),
    (
        "Discard all unstaged changes to {path}?",
        "Kassér alle ikke-tilføjede ændringer i {path}?",
        "Kasta alla ej tillagda ändringar i {path}?",
    ),
    ("Discard all…", "Kassér alt…", "Kasta allt…"),
    ("Discard changes…", "Kassér ændringer…", "Kasta ändringar…"),
    ("Discard hunk", "Kassér blok", "Kasta block"),
    (
        "Discard submodule changes…",
        "Kassér ændringer i undermodul…",
        "Kasta ändringar i undermodul…",
    ),
    (
        "Discard the selected changes from your working copy? This can't be undone.",
        "Kassér de valgte ændringer fra din arbejdskopi? Det kan ikke fortrydes.",
        "Kasta de valda ändringarna från din arbetskopia? Det går inte att ångra.",
    ),
    (
        "Discard the unstaged changes in {count} file(s)? New files are deleted; staged changes are kept. This can't be undone.",
        "Kassér de ikke-stagede ændringer i {count} fil(er)? Nye filer slettes; stagede ændringer bevares. Det kan ikke fortrydes.",
        "Kasta de ostagade ändringarna i {count} fil(er)? Nya filer raderas; stagade ändringar behålls. Det går inte att ångra.",
    ),
    ("Discard {count} lines", "Kassér {count} linjer", "Kasta {count} rader"),
    ("Dismiss", "Luk", "Stäng"),
    (
        "Double-click to initialize",
        "Dobbeltklik for at initialisere",
        "Dubbelklicka för att initiera",
    ),
    (
        "Double-click to open in a new tab",
        "Dobbeltklik for at åbne i en ny fane",
        "Dubbelklicka för att öppna i en ny flik",
    ),
    (
        "Download a repository from a URL.",
        "Hent et repository fra en URL.",
        "Hämta ett repo från en URL.",
    ),
    (
        "Download new commits, branches and tags from every remote.\nYour files and branches are not changed.",
        "Hent nye commits, grene og tags fra alle remotes.\nDine filer og grene ændres ikke.",
        "Hämta nya commits, grenar och taggar från alla remotes.\nDina filer och grenar ändras inte.",
    ),
    (
        "Drop this commit and carry on with the next one.",
        "Drop denne commit og fortsæt med den næste.",
        "Släpp denna commit och fortsätt med nästa.",
    ),
    ("Drop…", "Drop…", "Släpp…"),
    ("Drop commit…", "Drop commit…", "Släpp commit…"),
    (
        "Drop commit {commit} from {head}? Its changes are removed and the commits after it are rewritten, so a pushed branch then needs a force push.",
        "Drop commit {commit} fra {head}? Dens ændringer fjernes, og de efterfølgende commits omskrives, så en pushet gren derefter kræver et force push.",
        "Släpp commit {commit} från {head}? Dess ändringar tas bort och efterföljande commits skrivs om, så en pushad gren behöver sedan en force push.",
    ),
    (
        "Drop {count} commits…",
        "Drop {count} commits…",
        "Släpp {count} commits…",
    ),
    (
        "Drop {count} commits from {head}? Their changes are removed and the commits after them are rewritten, so a pushed branch then needs a force push.",
        "Drop {count} commits fra {head}? Deres ændringer fjernes, og de efterfølgende commits omskrives, så en pushet gren derefter kræver et force push.",
        "Släpp {count} commits från {head}? Deras ändringar tas bort och efterföljande commits skrivs om, så en pushad gren behöver sedan en force push.",
    ),
    ("Edit .gitmodules", "Redigér .gitmodules", "Redigera .gitmodules"),
    (
        "Edit remote {remote}",
        "Redigér remote {remote}",
        "Redigera remote {remote}",
    ),
    (
        "Editing commit message",
        "Redigerer commitbesked",
        "Redigerar commitmeddelande",
    ),
    ("Editor", "Editor", "Redigerare"),
    ("Edit…", "Redigér…", "Redigera…"),
    (
        "Every file that differs between them",
        "Alle filer, der er forskellige mellem dem",
        "Alla filer som skiljer sig mellan dem",
    ),
    ("Every hour", "Hver time", "Varje timme"),
    ("Every {count} minutes", "Hvert {count}. minut", "Var {count}:e minut"),
    ("Fetch", "Fetch", "Fetch"),
    ("Fetch automatically", "Hent automatisk", "Hämta automatiskt"),
    (
        "Fetch the upstream of {branch} and bring its new commits into your working copy.\nRight-click to choose merge or rebase.",
        "Henter upstream for {branch} og bringer dens nye commits ind i din arbejdskopi.\nHøjreklik for at vælge merge eller rebase.",
        "Hämtar upstream för {branch} och tar in dess nya commits i din arbetskopia.\nHögerklicka för att välja merge eller rebase.",
    ),
    ("Fetch {remote}", "Fetch {remote}", "Fetch {remote}"),
    (
        "Fetches the open repository in the background when you open it and then on this schedule. Remotes that would ask for a password are skipped.",
        "Henter det åbne repository i baggrunden, når du åbner det, og derefter efter denne plan. Remotes, der ville bede om en adgangskode, springes over.",
        "Hämtar det öppna repot i bakgrunden när du öppnar det och sedan enligt detta schema. Remotes som skulle fråga efter lösenord hoppas över.",
    ),
    ("File history", "Filhistorik", "Filhistorik"),
    (
        "File is too large to show",
        "Filen er for stor til at blive vist",
        "Filen är för stor för att visas",
    ),
    (
        "Find and open a repository",
        "Find og åbn et repository",
        "Hitta och öppna ett repo",
    ),
    (
        "Find and open another repository in a new tab.",
        "Find og åbn et andet repository i en ny fane.",
        "Hitta och öppna ett annat repo i en ny flik.",
    ),
    (
        "Find repository…  (Ctrl+P)",
        "Find repository…  (Ctrl+P)",
        "Hitta repo…  (Ctrl+P)",
    ),
    (
        "Finishing a merge: leave the message empty and press Continue above to use the default message.",
        "Afslutter en merge: lad beskeden være tom og tryk Fortsæt ovenfor for at bruge standardbeskeden.",
        "Slutför en merge: lämna meddelandet tomt och tryck Fortsätt ovan för att använda standardmeddelandet.",
    ),
    (
        "Force delete branch {branch}? Commits not on any other branch will be lost.",
        "Tving sletning af grenen {branch}? Commits, der ikke er på en anden gren, går tabt.",
        "Tvinga borttagning av grenen {branch}? Commits som inte finns på någon annan gren går förlorade.",
    ),
    (
        "Force delete {branch}…",
        "Tving sletning af {branch}…",
        "Tvinga borttagning av {branch}…",
    ),
    (
        "Branch {branch} is not fully merged. Force delete it? Commits not on any other branch will be lost.",
        "Grenen {branch} er ikke flettet helt. Tving sletning af den? Commits, der ikke er på en anden gren, går tabt.",
        "Grenen {branch} är inte helt sammanslagen. Tvinga borttagning av den? Commits som inte finns på någon annan gren går förlorade.",
    ),
    (
        "Force push {branch}? The remote branch is replaced with yours, dropping commits on it you haven't pulled. Git refuses if it changed since your last fetch.",
        "Force push {branch}? Grenen på remote erstattes med din, og commits på den, du ikke har pullet, forsvinder. Git nægter, hvis den er ændret siden din seneste fetch.",
        "Force-pusha {branch}? Grenen på remote ersätts med din, och commits på den som du inte har pullat försvinner. Git vägrar om den har ändrats sedan din senaste fetch.",
    ),
    ("Force push…", "Force push…", "Force-pusha…"),
    (
        "Found {count} repositories",
        "Fandt {count} repositories",
        "Hittade {count} repon",
    ),
    (
        "Free, open source Git client",
        "Gratis Git-klient med åben kildekode",
        "Gratis Git-klient med öppen källkod",
    ),
    ("GRAPH", "GRAF", "GRAF"),
    (
        "Generate a commit message from the staged changes with AI",
        "Generér en commitbesked ud fra de tilføjede ændringer med AI",
        "Generera ett commitmeddelande från de tillagda ändringarna med AI",
    ),
    (
        "Generate commit messages with AI: set up an endpoint in Settings",
        "Generér commitbeskeder med AI: opsæt et endpoint i Indstillinger",
        "Generera commitmeddelanden med AI: ställ in en endpoint i Inställningar",
    ),
    (
        "Git couldn't check this signature: the signer's key isn't available, or for SSH signatures gpg.ssh.allowedSignersFile isn't set up.",
        "Git kunne ikke kontrollere signaturen: underskriverens nøgle er ikke tilgængelig, eller for SSH-signaturer er gpg.ssh.allowedSignersFile ikke sat op.",
        "Git kunde inte kontrollera signaturen: undertecknarens nyckel är inte tillgänglig, eller för SSH-signaturer är gpg.ssh.allowedSignersFile inte inställd.",
    ),
    (
        "Git needs your credentials",
        "Git har brug for dine loginoplysninger",
        "Git behöver dina inloggningsuppgifter",
    ),
    (
        "GitMe needs Git, and it isn't installed yet.",
        "GitMe kræver Git, og det er ikke installeret endnu.",
        "GitMe behöver Git, och det är inte installerat än.",
    ),
    ("Graph columns", "Kolonner i grafen", "Kolumner i grafen"),
    (
        "Hard: discard all changes…",
        "Hård: kassér alle ændringer…",
        "Hård: kasta alla ändringar…",
    ),
    (
        "Hide all {what} from graph",
        "Skjul alle {what} fra grafen",
        "Dölj alla {what} från grafen",
    ),
    ("Hide from graph", "Skjul fra grafen", "Dölj från grafen"),
    ("Hide key", "Skjul nøgle", "Dölj nyckel"),
    ("General", "Generelt", "Allmänt"),
    ("Appearance", "Udseende", "Utseende"),
    ("Editor and terminal", "Editor og terminal", "Redigerare och terminal"),
    ("Fetching", "Hentning", "Hämtning"),
    (
        "Hide or show the sidebar",
        "Skjul eller vis sidepanelet",
        "Dölj eller visa sidopanelen",
    ),
    (
        "Follows your system unless you pick another.",
        "Følger dit system, medmindre du vælger et andet.",
        "Följer ditt system om du inte väljer ett annat.",
    ),
    (
        "No local branches are merged into {base}.",
        "Ingen lokale grene er flettet ind i {base}.",
        "Inga lokala grenar är sammanslagna med {base}.",
    ),
    (
        "Remove remote branches deleted on the remote, and local branches already merged into the main branch. You see the list first.",
        "Fjern fjerngrene, der er slettet på remoten, og lokale grene, der allerede er flettet ind i hovedgrenen. Du ser listen først.",
        "Ta bort fjärrgrenar som raderats på remoten, och lokala grenar som redan är sammanslagna med huvudgrenen. Du ser listan först.",
    ),
    (
        "Remove remote branches that no longer exist on {remotes}.",
        "Fjern fjerngrene, der ikke længere findes på {remotes}.",
        "Ta bort fjärrgrenar som inte längre finns på {remotes}.",
    ),
    (
        "Remove the submodule {path}? The removal is staged for you to commit.",
        "Fjern undermodulet {path}? Fjernelsen bliver staget, så du kan committe den.",
        "Ta bort undermodulen {path}? Borttagningen köas så att du kan committa den.",
    ),
    (
        "System follows your desktop's light or dark setting.",
        "System følger skrivebordets lyse eller mørke indstilling.",
        "System följer skrivbordets ljusa eller mörka inställning.",
    ),
    (
        "Hover an icon for what it does",
        "Hold musen over et ikon for at se, hvad det gør",
        "Håll pekaren över en ikon för att se vad den gör",
    ),
    (
        "Hide sidebar  (Ctrl+B)",
        "Skjul sidepanelet  (Ctrl+B)",
        "Dölj sidopanelen  (Ctrl+B)",
    ),
    ("History", "Historik", "Historik"),
    ("History of", "Historik for", "Historik för"),
    (
        "If you didn't set these up yourself, for example because the repository came from an archive or another person, open it safely. GitMe then runs git with them turned off.",
        "Hvis du ikke selv har sat dem op, fx fordi repositoriet kom fra et arkiv eller en anden person, så åbn det sikkert. GitMe kører så git med dem slået fra.",
        "Om du inte har ställt in dem själv, till exempel för att repot kom från ett arkiv eller en annan person, öppna det säkert. GitMe kör då git med dem avstängda.",
    ),
    (
        "Ignore all *.{extension} files",
        "Ignorér alle *.{extension}-filer",
        "Ignorera alla *.{extension}-filer",
    ),
    (
        "Ignore the folder {folder}/",
        "Ignorér mappen {folder}/",
        "Ignorera mappen {folder}/",
    ),
    ("Ignore {file}", "Ignorér {file}", "Ignorera {file}"),
    ("Initialize", "Initialisér", "Initiera"),
    ("Install Git", "Installér Git", "Installera Git"),
    (
        "Install Git opens Apple's installer for the Command Line Tools, which include Git. Click Install there; GitMe picks Git up as soon as you come back.",
        "Installér Git åbner Apples installationsprogram til Command Line Tools, som indeholder Git. Klik på Installér der; GitMe finder Git, så snart du kommer tilbage.",
        "Installera Git öppnar Apples installationsprogram för Command Line Tools, som innehåller Git. Klicka på Installera där; GitMe hittar Git så snart du kommer tillbaka.",
    ),
    (
        "Install Git opens the Git for Windows download page. Run the installer, then come back.",
        "Installér Git åbner downloadsiden for Git for Windows. Kør installationsprogrammet, og kom så tilbage.",
        "Installera Git öppnar nedladdningssidan för Git for Windows. Kör installationsprogrammet och kom sedan tillbaka.",
    ),
    (
        "Install it with your package manager, for example sudo apt install git, sudo dnf install git or sudo pacman -S git, then come back.",
        "Installér det med din pakkehåndtering, fx sudo apt install git, sudo dnf install git eller sudo pacman -S git, og kom så tilbage.",
        "Installera det med din pakethanterare, till exempel sudo apt install git, sudo dnf install git eller sudo pacman -S git, och kom sedan tillbaka.",
    ),
    (
        "Interactive rebase from here…",
        "Interaktiv rebase herfra…",
        "Interaktiv rebase härifrån…",
    ),
    (
        "Interactive rebase onto {commit}",
        "Interaktiv rebase oven på {commit}",
        "Interaktiv rebase ovanpå {commit}",
    ),
    ("Into folder", "I mappen", "Till mapp"),
    (
        "Keep staged changes in the working tree too",
        "Behold også tilføjede ændringer i arbejdskopien",
        "Behåll även tillagda ändringar i arbetskopian",
    ),
    (
        "Keep the current branch's version",
        "Behold den nuværende grens version",
        "Behåll den aktuella grenens version",
    ),
    (
        "Keep the version from the branch you're rebasing onto",
        "Behold versionen fra den gren, du rebaser oven på",
        "Behåll versionen från grenen du rebasar ovanpå",
    ),
    (
        "Keep the version from your commit being replayed",
        "Behold versionen fra din commit, der genafspilles",
        "Behåll versionen från din commit som spelas upp igen",
    ),
    ("Keyboard shortcuts", "Tastaturgenveje", "Kortkommandon"),
    ("Language", "Sprog", "Språk"),
    (
        "Leave empty for local models",
        "Lad stå tomt for lokale modeller",
        "Lämna tomt för lokala modeller",
    ),
    ("Light", "Lyst", "Ljust"),
    ("Load more commits", "Indlæs flere commits", "Läs in fler commits"),
    (
        "Loading older history…",
        "Indlæser ældre historik…",
        "Läser in äldre historik…",
    ),
    ("Local", "Lokale", "Lokala"),
    ("Mark as resolved", "Markér som løst", "Markera som löst"),
    ("Mark resolved", "Markér løst", "Markera löst"),
    ("Max input tokens", "Maks. input-tokens", "Max antal input-tokens"),
    ("Merge", "Merge", "Merge"),
    (
        "Merge {branch} into {head}",
        "Merge {branch} ind i {head}",
        "Merga {branch} in i {head}",
    ),
    ("Message (optional)", "Besked (valgfri)", "Meddelande (valfritt)"),
    (
        "Mixed: keep changes unstaged",
        "Blandet: behold ændringer ikke-tilføjede",
        "Blandad: behåll ändringar ej tillagda",
    ),
    ("Model", "Model", "Modell"),
    ("Move down", "Flyt ned", "Flytta ned"),
    ("Move through commits", "Gå gennem commits", "Gå igenom commits"),
    ("Move up", "Flyt op", "Flytta upp"),
    ("Name", "Navn", "Namn"),
    ("New branch", "Ny gren", "Ny gren"),
    ("New branch at {commit}", "Ny gren ved {commit}", "Ny gren vid {commit}"),
    ("New branch from here…", "Ny gren herfra…", "Ny gren härifrån…"),
    ("New branch here…", "Ny gren her…", "Ny gren här…"),
    ("New repository", "Nyt repository", "Nytt repo"),
    ("New repository…", "Nyt repository…", "Nytt repo…"),
    ("New tab  (Ctrl+P)", "Ny fane  (Ctrl+P)", "Ny flik  (Ctrl+P)"),
    ("New tag at {commit}", "Nyt tag ved {commit}", "Ny tagg vid {commit}"),
    ("New tag here…", "Nyt tag her…", "Ny tagg här…"),
    ("Next", "Næste", "Nästa"),
    (
        "Next / previous search match",
        "Næste / forrige søgeresultat",
        "Nästa / föregående träff",
    ),
    ("Next / previous tab", "Næste / forrige fane", "Nästa / föregående flik"),
    (
        "No commits touch this file",
        "Ingen commits rører denne fil",
        "Inga commits rör denna fil",
    ),
    (
        "No conflicts left. Stage your changes and continue.",
        "Ingen konflikter tilbage. Tilføj dine ændringer og fortsæt.",
        "Inga konflikter kvar. Lägg till dina ändringar och fortsätt.",
    ),
    (
        "No content changes",
        "Ingen ændringer i indholdet",
        "Inga ändringar i innehållet",
    ),
    ("No differences", "Ingen forskelle", "Inga skillnader"),
    ("No matches", "Ingen resultater", "Inga träffar"),
    (
        "No terminal found. Choose your terminal in Settings.",
        "Ingen terminal fundet. Vælg din terminal i Indstillinger.",
        "Ingen terminal hittades. Välj din terminal i Inställningar.",
    ),
    (
        "Not a valid name: no spaces, no ~ ^ : ? * [ \\, and it can't start with - or .",
        "Ikke et gyldigt navn: ingen mellemrum, ingen ~ ^ : ? * [ \\, og det må ikke starte med - eller .",
        "Inte ett giltigt namn: inga mellanslag, inga ~ ^ : ? * [ \\, och det får inte börja med - eller .",
    ),
    ("Not committed yet", "Ikke committet endnu", "Inte committad än"),
    (
        "Not in this version",
        "Findes ikke i denne version",
        "Finns inte i denna version",
    ),
    ("Not on a branch", "Ikke på en gren", "Inte på en gren"),
    (
        "Nothing to undo on this branch.",
        "Intet at fortryde på denne gren.",
        "Inget att ångra på denna gren.",
    ),
    ("OK", "OK", "OK"),
    ("Off", "Fra", "Av"),
    (
        "Oldest commit first. Squash and fixup fold a commit into the one above it.",
        "Ældste commit først. Squash og fixup folder en commit ind i den ovenover.",
        "Äldsta commit först. Squash och fixup viker in en commit i den ovanför.",
    ),
    (
        "Only commits on the current branch can be edited.",
        "Kun commits på den nuværende gren kan redigeres.",
        "Bara commits på den aktuella grenen kan redigeras.",
    ),
    (
        "Only for repositories you trust",
        "Kun for repositories, du stoler på",
        "Bara för repon du litar på",
    ),
    (
        "Open a merge or pull request for what you pushed:",
        "Opret en merge- eller pull-request for det, du har pushet:",
        "Skapa en merge- eller pull-request för det du har pushat:",
    ),
    (
        "Open a terminal in the repository",
        "Åbn en terminal i repositoriet",
        "Öppna en terminal i repot",
    ),
    ("Open anyway", "Åbn alligevel", "Öppna ändå"),
    ("Open file", "Åbn fil", "Öppna fil"),
    ("Open in new tab", "Åbn i ny fane", "Öppna i ny flik"),
    ("Open repository", "Åbn repository", "Öppna repo"),
    ("Open repository…", "Åbn repository…", "Öppna repo…"),
    ("Open safely", "Åbn sikkert", "Öppna säkert"),
    (
        "Open the repository in your editor",
        "Åbn repositoriet i din editor",
        "Öppna repot i din redigerare",
    ),
    (
        "Optional. Works with any OpenAI-compatible API. When you click the sparkle button in the commit box, the staged diff is sent to this endpoint; nothing is sent otherwise.",
        "Valgfrit. Virker med enhver OpenAI-kompatibel API. Når du klikker på gnist-knappen i commitfeltet, sendes den tilføjede diff til dette endpoint; ellers sendes intet.",
        "Valfritt. Fungerar med alla OpenAI-kompatibla API:er. När du klickar på gnistknappen i commitrutan skickas den tillagda diffen till denna endpoint; annars skickas inget.",
    ),
    (
        "Optional: the endpoint's first model is used",
        "Valgfri: endpointets første model bruges",
        "Valfritt: endpointens första modell används",
    ),
    ("Other", "Anden", "Annan"),
    ("Parents", "Forældre", "Föräldrar"),
    (
        "Pick a commit on the current branch.",
        "Vælg en commit på den nuværende gren.",
        "Välj en commit på den aktuella grenen.",
    ),
    (
        "Pick a folder to open in a new tab. Ctrl+P finds repositories for you.",
        "Vælg en mappe, der skal åbnes i en ny fane. Ctrl+P finder repositories for dig.",
        "Välj en mapp att öppna i en ny flik. Ctrl+P hittar repon åt dig.",
    ),
    ("Pop", "Pop", "Pop"),
    ("Previous", "Forrige", "Föregående"),
    (
        "Publish {branch} to the remote and set it as the upstream.\nRight-click to force push.",
        "Udgiv {branch} på remote og sæt den som upstream.\nHøjreklik for at force pushe.",
        "Publicera {branch} på remote och sätt den som upstream.\nHögerklicka för att force-pusha.",
    ),
    ("Pull", "Pull", "Pull"),
    (
        "Pull and Push use this remote branch, and the sidebar shows how far apart they are.",
        "Pull og Push bruger denne gren på remote, og sidepanelet viser, hvor langt de er fra hinanden.",
        "Pull och Push använder denna gren på remote, och sidopanelen visar hur långt isär de är.",
    ),
    ("Pull with merge", "Pull med merge", "Pull med merge"),
    ("Pull with rebase", "Pull med rebase", "Pull med rebase"),
    ("Push", "Push", "Push"),
    (
        "Push all tags to {remote}",
        "Push alle tags til {remote}",
        "Pusha alla taggar till {remote}",
    ),
    ("Push to {remote}", "Push til {remote}", "Pusha till {remote}"),
    ("Rebase", "Rebase", "Rebase"),
    (
        "Rebase {head} onto {branch}",
        "Rebase {head} oven på {branch}",
        "Rebasa {head} ovanpå {branch}",
    ),
    (
        "Rebasing commit {done} of {total}",
        "Rebaser commit {done} af {total}",
        "Rebasar commit {done} av {total}",
    ),
    ("Recent", "Seneste", "Senaste"),
    ("Refresh", "Opdatér", "Uppdatera"),
    ("Remote", "Remote", "Remote"),
    (
        "Remove the remote {remote}? Its remote branches disappear from GitMe; nothing on the server changes.",
        "Fjern remoten {remote}? Dens grene forsvinder fra GitMe; intet ændres på serveren.",
        "Ta bort remoten {remote}? Dess grenar försvinner från GitMe; inget ändras på servern.",
    ),
    ("Remove…", "Fjern…", "Ta bort…"),
    ("Rename", "Omdøb", "Byt namn"),
    ("Rename {branch}", "Omdøb {branch}", "Byt namn på {branch}"),
    ("Rename…", "Omdøb…", "Byt namn…"),
    (
        "Reorder, squash, edit or drop the commits made after this one",
        "Ændr rækkefølge, squash, redigér eller drop commits efter denne",
        "Ändra ordning, squasha, redigera eller släpp commits efter denna",
    ),
    ("Repository URL", "Repository-URL", "Repo-URL"),
    (
        "Replace the remote branch with yours",
        "Erstat grenen på remote med din",
        "Ersätt grenen på remote med din",
    ),
    ("Reset {head} to here", "Nulstil {head} hertil", "Återställ {head} hit"),
    (
        "Reset {head} to {branch}",
        "Nulstil {head} til {branch}",
        "Återställ {head} till {branch}",
    ),
    (
        "Reset {head} to {commit} and discard all uncommitted changes?",
        "Nulstil {head} til {commit} og kassér alle ikke-committede ændringer?",
        "Återställ {head} till {commit} och kasta alla ändringar som inte är committade?",
    ),
    (
        "Resolve and mark every conflicted file first.",
        "Løs og markér alle filer med konflikter først.",
        "Lös och markera alla filer med konflikter först.",
    ),
    ("Resolved", "Løst", "Löst"),
    (
        "Restore the most recent stash and remove it from the stash list.",
        "Gendan den seneste stash og fjern den fra listen.",
        "Återställ den senaste stashen och ta bort den från listan.",
    ),
    ("Revert", "Revert", "Revert"),
    (
        "Revert {count} commits",
        "Revert {count} commits",
        "Reverta {count} commits",
    ),
    ("Reverted newest first", "Revertes nyeste først", "Revertas nyast först"),
    (
        "Right-click to choose columns",
        "Højreklik for at vælge kolonner",
        "Högerklicka för att välja kolumner",
    ),
    ("SHA", "SHA", "SHA"),
    ("Save", "Gem", "Spara"),
    (
        "Save uncommitted changes, including new files, and clean the working tree. You can pick which files.\nBring them back later with Pop.",
        "Gem ikke-committede ændringer, inklusive nye filer, og ryd arbejdskopien. Du kan vælge hvilke filer.\nHent dem tilbage senere med Pop.",
        "Spara ändringar som inte är committade, inklusive nya filer, och rensa arbetskopian. Du kan välja vilka filer.\nHämta tillbaka dem senare med Pop.",
    ),
    (
        "Saves the chosen changes, including new files, and removes them from the working tree.",
        "Gemmer de valgte ændringer, inklusive nye filer, og fjerner dem fra arbejdskopien.",
        "Sparar de valda ändringarna, inklusive nya filer, och tar bort dem från arbetskopian.",
    ),
    ("Search history", "Søg i historik", "Sök i historik"),
    (
        "Search message, author, hash or file name",
        "Søg efter besked, forfatter, hash eller filnavn",
        "Sök på meddelande, författare, hash eller filnamn",
    ),
    ("Search repositories", "Søg efter repositories", "Sök efter repon"),
    (
        "Search branches and repositories",
        "Søg efter grene og repositories",
        "Sök efter grenar och repon",
    ),
    (
        "Searching your home folder…",
        "Søger i din hjemmemappe…",
        "Söker i din hemmapp…",
    ),
    ("Searching…", "Søger…", "Söker…"),
    (
        "Sends a SHA-256 hash of each visible author's email address to gravatar.com. Pictures are cached for a week, and authors without one keep their initials.",
        "Sender en SHA-256-hash af hver synlig forfatters e-mailadresse til gravatar.com. Billeder gemmes i en uge, og forfattere uden billede beholder deres initialer.",
        "Skickar en SHA-256-hash av varje synlig författares e-postadress till gravatar.com. Bilder sparas i en vecka, och författare utan bild behåller sina initialer.",
    ),
    (
        "Sent only to git for this request and never saved by GitMe.",
        "Sendes kun til git for denne forespørgsel og gemmes aldrig af GitMe.",
        "Skickas bara till git för denna förfrågan och sparas aldrig av GitMe.",
    ),
    ("Set upstream", "Sæt upstream", "Sätt upstream"),
    ("Set upstream…", "Sæt upstream…", "Sätt upstream…"),
    ("Settings", "Indstillinger", "Inställningar"),
    (
        "Show all {what} in graph",
        "Vis alle {what} i grafen",
        "Visa alla {what} i grafen",
    ),
    (
        "Show author pictures from Gravatar",
        "Vis forfatterbilleder fra Gravatar",
        "Visa författarbilder från Gravatar",
    ),
    (
        "Show changes in one column",
        "Vis ændringer i én kolonne",
        "Visa ändringar i en kolumn",
    ),
    ("Show in graph", "Vis i grafen", "Visa i grafen"),
    ("Show key", "Vis nøgle", "Visa nyckel"),
    (
        "Show sidebar  (Ctrl+B)",
        "Vis sidepanelet  (Ctrl+B)",
        "Visa sidopanelen  (Ctrl+B)",
    ),
    (
        "Show old and new side by side",
        "Vis gammelt og nyt side om side",
        "Visa gammalt och nytt sida vid sida",
    ),
    ("Sign-in cancelled.", "Login annulleret.", "Inloggningen avbröts."),
    ("Show in the graph", "Vis i grafen", "Visa i grafen"),
    ("Signature", "Signatur", "Signatur"),
    (
        "Signed with a revoked key",
        "Signeret med en tilbagekaldt nøgle",
        "Signerad med en återkallad nyckel",
    ),
    (
        "Signed, can't be checked",
        "Signeret, kan ikke kontrolleres",
        "Signerad, kan inte kontrolleras",
    ),
    ("Signed, expired", "Signeret, udløbet", "Signerad, utgången"),
    (
        "Signed, key not trusted",
        "Signeret, nøglen er ikke betroet",
        "Signerad, nyckeln är inte betrodd",
    ),
    ("Size", "Størrelse", "Storlek"),
    ("Skip commit", "Spring commit over", "Hoppa över commit"),
    (
        "Skip this commit? Its changes will not be applied.",
        "Spring denne commit over? Dens ændringer bliver ikke anvendt.",
        "Hoppa över denna commit? Dess ändringar tillämpas inte.",
    ),
    (
        "Soft: keep changes staged",
        "Blød: behold ændringer tilføjede",
        "Mjuk: behåll ändringar tillagda",
    ),
    (
        "Some of these commits are already pushed: rebasing rewrites history others may have.",
        "Nogle af disse commits er allerede pushet: rebase omskriver historik, som andre kan have.",
        "Några av dessa commits är redan pushade: rebase skriver om historik som andra kan ha.",
    ),
    ("Stage", "Tilføj", "Lägg till"),
    (
        "Squash {count} commits",
        "Squash {count} commits",
        "Squasha {count} commits",
    ),
    ("Stage 1 line", "Tilføj 1 linje", "Lägg till 1 rad"),
    ("Stage all", "Tilføj alle", "Lägg till alla"),
    ("Stage file", "Tilføj fil", "Lägg till fil"),
    ("Stage hunk", "Tilføj blok", "Lägg till block"),
    (
        "Stage some changes first, then generate a commit message with AI",
        "Tilføj først nogle ændringer, og generér så en commitbesked med AI",
        "Lägg först till några ändringar och generera sedan ett commitmeddelande med AI",
    ),
    (
        "Stage the changes you want to commit first.",
        "Tilføj først de ændringer, du vil committe.",
        "Lägg först till de ändringar du vill committa.",
    ),
    (
        "Stage the file as resolved",
        "Tilføj filen som løst",
        "Lägg till filen som löst",
    ),
    (
        "Stage {count} lines",
        "Tilføj {count} linjer",
        "Lägg till {count} rader",
    ),
    ("Staged", "Tilføjet", "Tillagda"),
    ("Start rebase", "Start rebase", "Starta rebase"),
    ("Stash", "Stash", "Stash"),
    ("Stash changes", "Stash ændringer", "Stasha ändringar"),
    ("Stashes", "Stashes", "Stashar"),
    (
        "Stop tracking {upstream}",
        "Stop med at følge {upstream}",
        "Sluta följa {upstream}",
    ),
    (
        "Stored only in GitMe's settings file, readable by your user account alone.",
        "Gemmes kun i GitMes indstillingsfil, som kun din brugerkonto kan læse.",
        "Sparas bara i GitMes inställningsfil, som bara ditt användarkonto kan läsa.",
    ),
    ("Subject", "Emne", "Rubrik"),
    ("Submodules", "Undermoduler", "Undermoduler"),
    ("Swap", "Byt om", "Byt plats"),
    (
        "Swaps places with the commit above",
        "Bytter plads med committen ovenover",
        "Byter plats med committen ovanför",
    ),
    (
        "Swaps places with the commit below",
        "Bytter plads med committen nedenunder",
        "Byter plats med committen nedanför",
    ),
    (
        "Switched, but your changes conflict with this branch. Resolve the conflicts; a copy stays in the stash.",
        "Skiftet, men dine ændringer er i konflikt med denne gren. Løs konflikterne; en kopi bliver i stash.",
        "Bytt, men dina ändringar krockar med denna gren. Lös konflikterna; en kopia ligger kvar i stashen.",
    ),
    ("System", "System", "System"),
    ("Tags", "Tags", "Taggar"),
    (
        "Take the incoming version",
        "Tag den indkommende version",
        "Ta den inkommande versionen",
    ),
    (
        "Tell me when a new version of GitMe is out",
        "Giv besked, når der kommer en ny version af GitMe",
        "Meddela mig när en ny version av GitMe finns",
    ),
    ("Terminal", "Terminal", "Terminal"),
    ("Test connection", "Test forbindelse", "Testa anslutning"),
    (
        "The endpoint URL contains characters that are not allowed.",
        "Endpoint-URL'en indeholder tegn, der ikke er tilladt.",
        "Endpoint-URL:en innehåller tecken som inte är tillåtna.",
    ),
    (
        "The endpoint answered without a message.",
        "Endpointet svarede uden en besked.",
        "Endpointen svarade utan ett meddelande.",
    ),
    (
        "The endpoint did not answer with JSON.",
        "Endpointet svarede ikke med JSON.",
        "Endpointen svarade inte med JSON.",
    ),
    (
        "The endpoint offers no models. Set one in Settings.",
        "Endpointet tilbyder ingen modeller. Angiv en i Indstillinger.",
        "Endpointen erbjuder inga modeller. Ange en i Inställningar.",
    ),
    (
        "The first commit can't be squashed: there is nothing above it to fold into.",
        "Den første commit kan ikke squashes: der er intet ovenover at folde den ind i.",
        "Den första commiten kan inte squashas: det finns inget ovanför att vika in den i.",
    ),
    (
        "The model returned an empty message.",
        "Modellen returnerede en tom besked.",
        "Modellen returnerade ett tomt meddelande.",
    ),
    (
        "The push of {branch} was rejected: the remote has commits you don't have.",
        "Push af {branch} blev afvist: remote har commits, du ikke har.",
        "Pushen av {branch} avvisades: remote har commits som du inte har.",
    ),
    ("Theme", "Tema", "Tema"),
    (
        "Theme, AI commit messages and keyboard shortcuts.",
        "Tema, AI-commitbeskeder og tastaturgenveje.",
        "Tema, AI-commitmeddelanden och kortkommandon.",
    ),
    (
        "There are merge commits after this one, so it can't be edited here.",
        "Der er merge-commits efter denne, så den kan ikke redigeres her.",
        "Det finns merge-commits efter denna, så den kan inte redigeras här.",
    ),
    (
        "There are merge commits after this one, so it can't be rebased here.",
        "Der er merge-commits efter denne, så den kan ikke rebases her.",
        "Det finns merge-commits efter denna, så den kan inte rebasas här.",
    ),
    (
        "There are no commits after this one.",
        "Der er ingen commits efter denne.",
        "Det finns inga commits efter denna.",
    ),
    (
        "There are no changes to stash.",
        "Der er ingen ændringer at stashe.",
        "Det finns inga ändringar att stasha.",
    ),
    (
        "There are no stashes to restore.",
        "Der er ingen stashes at gendanne.",
        "Det finns inga stashar att återställa.",
    ),
    (
        "This branch has no upstream yet. Push it to publish it.",
        "Denne gren har ingen upstream endnu. Push den for at udgive den.",
        "Denna gren har ingen upstream än. Pusha den för att publicera den.",
    ),
    (
        "This repository can make git run programs",
        "Dette repository kan få git til at køre programmer",
        "Detta repo kan få git att köra program",
    ),
    (
        "This repository has no remote to push to. Right-click Remote in the sidebar to add one.",
        "Dette repository har ingen remote at pushe til. Højreklik på Remote i sidepanelet for at tilføje en.",
        "Detta repo har ingen remote att pusha till. Högerklicka på Remote i sidopanelen för att lägga till en.",
    ),
    (
        "Tracking {upstream}\n{ahead} commit(s) to push, {behind} commit(s) to pull",
        "Følger {upstream}\n{ahead} commit(s) at pushe, {behind} commit(s) at pulle",
        "Följer {upstream}\n{ahead} commit(s) att pusha, {behind} commit(s) att pulla",
    ),
    ("URL", "URL", "URL"),
    (
        "Uncommitted changes are kept; git refuses if they would be overwritten.",
        "Ikke-committede ændringer beholdes; git nægter, hvis de ville blive overskrevet.",
        "Ändringar som inte är committade behålls; git vägrar om de skulle skrivas över.",
    ),
    ("Undo  (Ctrl+Z)", "Fortryd  (Ctrl+Z)", "Ångra  (Ctrl+Z)"),
    (
        "Undo \"{change}\"? {keeps}",
        "Fortryd \"{change}\"? {keeps}",
        "Ångra \"{change}\"? {keeps}",
    ),
    (
        "Undo everything done so far and return to the state before you started.",
        "Fortryd alt, der er gjort indtil nu, og gå tilbage til tilstanden før du startede.",
        "Ångra allt som gjorts hittills och gå tillbaka till läget innan du började.",
    ),
    (
        "Undo the last change on the branch",
        "Fortryd den seneste ændring på grenen",
        "Ångra den senaste ändringen på grenen",
    ),
    (
        "Undo the last change on this branch: {change}",
        "Fortryd den seneste ændring på denne gren: {change}",
        "Ångra den senaste ändringen på denna gren: {change}",
    ),
    ("Unstage", "Fjern", "Ta bort"),
    ("Unstage 1 line", "Fjern 1 linje", "Ta bort 1 rad"),
    ("Unstage all", "Fjern alle", "Ta bort alla"),
    ("Unstage file", "Fjern fil", "Ta bort fil"),
    ("Unstage hunk", "Fjern blok", "Ta bort block"),
    ("Unstage {count} lines", "Fjern {count} linjer", "Ta bort {count} rader"),
    ("Unstaged", "Ikke tilføjet", "Ej tillagda"),
    (
        "Up/Down select · Enter open · Esc close",
        "Op/Ned vælg · Enter åbn · Esc luk",
        "Upp/Ned välj · Enter öppna · Esc stäng",
    ),
    (
        "Update to {version}",
        "Opdatér til {version}",
        "Uppdatera till {version}",
    ),
    ("Update {path}", "Opdatér {path}", "Uppdatera {path}"),
    (
        "Upload your commits on {branch} to {upstream}.\nRight-click to force push.",
        "Upload dine commits på {branch} til {upstream}.\nHøjreklik for at force pushe.",
        "Ladda upp dina commits på {branch} till {upstream}.\nHögerklicka för att force-pusha.",
    ),
    ("Upstream of {branch}", "Upstream for {branch}", "Upstream för {branch}"),
    (
        "Use an https:// URL. Plain http is only allowed for a model running on this computer.",
        "Brug en https://-URL. Almindelig http er kun tilladt for en model, der kører på denne computer.",
        "Använd en https://-URL. Vanlig http är bara tillåten för en modell som körs på denna dator.",
    ),
    ("Use ours", "Brug vores", "Använd vår"),
    ("Use theirs", "Brug deres", "Använd deras"),
    ("Verified", "Verificeret", "Verifierad"),
    (
        "Will clone into {folder}",
        "Klones til {folder}",
        "Klonas till {folder}",
    ),
    (
        "Working… you can keep browsing, actions are paused until it finishes.",
        "Arbejder… du kan blive ved med at kigge rundt, handlinger venter, til det er færdigt.",
        "Arbetar… du kan fortsätta titta runt, åtgärder väntar tills det är klart.",
    ),
    ("Yes", "Ja", "Ja"),
    (
        "You can also right-click the graph's header to choose them.",
        "Du kan også højreklikke på grafens overskrift for at vælge dem.",
        "Du kan också högerklicka på grafens rubrik för att välja dem.",
    ),
    (
        "Your changes from that commit stay staged.",
        "Dine ændringer fra den commit forbliver tilføjede.",
        "Dina ändringar från den commiten förblir tillagda.",
    ),
    (
        "Zoom in, out, reset",
        "Zoom ind, ud, nulstil",
        "Zooma in, ut, återställ",
    ),
    ("at {commit}", "ved {commit}", "vid {commit}"),
    ("branches of {remote}", "grene på {remote}", "grenar på {remote}"),
    ("detached HEAD", "frakoblet HEAD", "frånkopplad HEAD"),
    (
        "for repositories outside your home folder or deeper than 4 levels",
        "til repositories uden for din hjemmemappe eller dybere end 4 niveauer",
        "för repon utanför din hemmapp eller djupare än 4 nivåer",
    ),
    ("git not found", "git ikke fundet", "git hittades inte"),
    ("in the working copy", "i arbejdskopien", "i arbetskopian"),
    ("not initialized", "ikke initialiseret", "inte initierad"),
    ("recent", "seneste", "senaste"),
    ("Conflicted", "Konflikter", "Konflikter"),
    (
        "Conflict {n} of {total}",
        "Konflikt {n} af {total}",
        "Konflikt {n} av {total}",
    ),
    ("Use selected lines", "Brug valgte linjer", "Använd valda rader"),
    ("Use both", "Brug begge", "Använd båda"),
    ("Ours", "Vores", "Vår"),
    ("Theirs", "Deres", "Deras"),
    ("Common ancestor", "Fælles forfader", "Gemensam förfader"),
    ("Resolving {file}", "Løser {file}", "Löser {file}"),
    (
        "Click to keep this line, Shift-click to keep a range",
        "Klik for at beholde linjen, Shift-klik for at beholde et område",
        "Klicka för att behålla raden, Skift-klicka för att behålla ett intervall",
    ),
    ("Mark all resolved", "Markér alle som løst", "Markera alla som lösta"),
    (
        "Your stashed changes conflict with this branch.",
        "Dine stashede ændringer er i konflikt med denne gren.",
        "Dina stashade ändringar krockar med den här grenen.",
    ),
    (
        "A copy of your changes stays in the stash until you drop it.",
        "En kopi af dine ændringer bliver i stashen, indtil du sletter den.",
        "En kopia av dina ändringar ligger kvar i stashen tills du tar bort den.",
    ),
    ("branch", "gren", "gren"),
    ("remote branch", "remote-gren", "fjärrgren"),
    ("staged", "tilføjet", "tillagd"),
    ("stashes", "stashes", "stashar"),
    ("tags", "tags", "taggar"),
    ("unstaged", "ikke tilføjet", "ej tillagd"),
    ("{action} paused", "{action} sat på pause", "{action} pausad"),
    (
        "{count} changed files",
        "{count} ændrede filer",
        "{count} ändrade filer",
    ),
    ("{count} commits", "{count} commits", "{count} commits"),
    (
        "{count} commits selected",
        "{count} commits valgt",
        "{count} commits valda",
    ),
    (
        "{count} conflicted files: open each one, pick ours or theirs or edit it, then mark it resolved.",
        "{count} filer med konflikter: åbn hver af dem, vælg vores eller deres eller ret dem, og markér dem som løst.",
        "{count} filer med konflikter: öppna var och en, välj vår eller deras eller redigera dem, och markera dem som lösta.",
    ),
    ("{count} matches", "{count} resultater", "{count} träffar"),
    ("{current} of {total}", "{current} af {total}", "{current} av {total}"),
    ("{from} to {to}", "{from} til {to}", "{from} till {to}"),
    (
        "{key}+O opens the repository and Open file opens a file with this command; the path is passed as the last argument.",
        "{key}+O åbner repositoriet, og Åbn fil åbner en fil med denne kommando; stien gives som sidste argument.",
        "{key}+O öppnar repot och Öppna fil öppnar en fil med detta kommando; sökvägen skickas som sista argument.",
    ),
    (
        "{key}+T opens the repository in this terminal; the folder is passed as the last argument, for example {example}. Leave it empty to use the system's terminal.",
        "{key}+T åbner repositoriet i denne terminal; mappen gives som sidste argument, fx {example}. Lad stå tomt for at bruge systemets terminal.",
        "{key}+T öppnar repot i denna terminal; mappen skickas som sista argument, till exempel {example}. Lämna tomt för att använda systemets terminal.",
    ),
    (
        "{repository} has settings or hooks that git runs automatically, even while GitMe only reads the repository:",
        "{repository} har indstillinger eller hooks, som git kører automatisk, selv mens GitMe kun læser repositoriet:",
        "{repository} har inställningar eller hooks som git kör automatiskt, även när GitMe bara läser repot:",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn used() -> Vec<String> {
        let mut found = Vec::new();
        let mut files = vec![std::path::PathBuf::from("src")];
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") || path.ends_with("i18n.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for call in ["tr(", "trf("] {
                for (start, _) in source.match_indices(call) {
                    let before = source[..start].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let Some(rest) = source[start + call.len()..].trim_start().strip_prefix('"') else {
                        continue;
                    };
                    let mut text = String::new();
                    let mut chars = rest.chars();
                    while let Some(c) = chars.next() {
                        match c {
                            '"' => break,
                            '\\' => match chars.next() {
                                Some('n') => text.push('\n'),
                                Some('\n') => {
                                    let skipped: String = chars.clone().take_while(|c| c.is_whitespace()).collect();
                                    for _ in skipped.chars() {
                                        chars.next();
                                    }
                                }
                                Some(other) => text.push(other),
                                None => break,
                            },
                            c => text.push(c),
                        }
                    }
                    found.push(text);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    #[test]
    fn every_text_is_translated() {
        let missing: Vec<String> = used()
            .into_iter()
            .filter(|t| !table().contains_key(t.as_str()))
            .collect();
        assert!(missing.is_empty(), "missing translations:\n{}", missing.join("\n"));
    }

    #[test]
    fn no_unused_or_duplicate_translations() {
        let used = used();
        let unused: Vec<&str> = TEXTS
            .iter()
            .map(|t| t.0)
            .filter(|t| !used.iter().any(|u| u == t))
            .collect();
        assert!(unused.is_empty(), "unused translations:\n{}", unused.join("\n"));
        assert_eq!(table().len(), TEXTS.len(), "a text is listed twice");
    }

    #[test]
    fn translations_keep_their_placeholders() {
        for (en, da, sv) in TEXTS {
            let names = |text: &str| {
                let mut names: Vec<String> = text
                    .split('{')
                    .skip(1)
                    .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_string()))
                    .collect();
                names.sort();
                names
            };
            assert_eq!(names(en), names(da), "{en}");
            assert_eq!(names(en), names(sv), "{en}");
        }
    }
}
