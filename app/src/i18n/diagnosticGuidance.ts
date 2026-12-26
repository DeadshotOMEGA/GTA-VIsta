import type { Diagnostics, Finding } from '../diagnostics'

// Only translate known guidance. Always preserve the original evidence and script excerpts.
const nl = new Map<string, string>([
  ['The private diagnostic tools are missing or damaged. Restore the complete GTA VIsta preview.', 'De ingebouwde diagnosehulpmiddelen ontbreken of zijn beschadigd. Herstel de volledige preview van GTA VIsta.'],
  ['Diagnostic check cancelled.', 'Diagnose geannuleerd.'],
  ['Checks require a recognized VISE 0.9.0 or 0.9.1 bundle for game build 1.0.2.1.', 'Voor deze controles is een herkende VISE-bundel van versie 0.9.0 of 0.9.1 voor gamebuild 1.0.2.1 vereist.'],
  ['The VISE check could not finish. Check the runner, profile and diagnostic resources.', 'De VISE-controle is niet voltooid. Controleer de runner, het profiel en de diagnosebestanden.'],
  ['Diagnostic output unavailable.', 'De diagnoseresultaten zijn niet beschikbaar.'],
  ['Another diagnostic check is running.', 'Er wordt al een diagnose uitgevoerd.'],
  ['The active game changed.', 'Het actieve spel is gewijzigd.'],
  ['Successful checks', 'Geslaagde controles'],
  ['Doctor reported no problems in these checks.', 'Doctor heeft bij deze controles geen problemen gevonden.'],
  ['VISE observed long frames. A busy frame does not identify a failing mod.', 'VISE registreerde frames die lang duurden. Hieruit blijkt niet welke mod de vertraging veroorzaakte.'],
  ['A monitoring hook could not attach. A mod may already be observing this function. This does not establish a gameplay failure.', 'De bewaking kon niet worden gestart. Mogelijk bewaakt een mod deze functie al. Dit bewijst niet dat er een probleem in het spel is.'],
  ['Open runtime logs to review the original lines and surrounding events.', 'Open de logboeken om de oorspronkelijke regels en omliggende gebeurtenissen te bekijken.'],
  ['The log includes interface rendering, asset or phone events. Check the display if something looks wrong.', 'Het logboek bevat gebeurtenissen over de interface, bestanden of telefoon. Controleer de weergave bij zichtbare problemen.'],
  ['VISE recorded a pause followed by a recovery.', 'VISE registreerde een onderbreking waarna de verwerking werd hervat.'],
  ['These are historical observations. Check the most recent game session before attributing them to a current mod.', 'Deze meldingen komen uit eerdere sessies. Controleer de laatste spelsessie voordat je ze aan een geïnstalleerde mod toeschrijft.'],
  ['Plugin check', 'Plug-incontrole'],
  ['Review the installed file and its loader in Installations.', 'Bekijk het geïnstalleerde bestand en de bijbehorende lader in Installaties.'],
  ['HUD Meters uses ViceHook', 'HUD Meters gebruikt ViceHook'],
  ['The signed rule lists ViceHook, so a VISE entry point may be unnecessary. Startup was logged on an earlier setup. The current loader has not been verified in game.', 'De ondertekende regel vermeldt ViceHook. Een VISE-ingangspunt is daarom mogelijk overbodig. Het logboek bevestigt de start bij een eerdere configuratie. De huidige lader is nog niet in het spel geverifieerd.'],
  ['Review the ViceHook provider and check the next session after updates.', 'Controleer de ViceHook-provider en bekijk na updates de volgende spelsessie.'],
  ['HUD Meters reported startup via ViceHook despite the missing VISE entry point.', 'HUD Meters meldde dat het via ViceHook is gestart, ondanks het ontbrekende VISE-ingangspunt.'],
  ['Check the ViceHook provider if the HUD is missing in game.', 'Controleer de ViceHook-provider als de HUD in het spel ontbreekt.'],
  ['Keep the assets in place. The affected files match their recorded hashes.', 'Laat deze bestanden staan. Ze komen overeen met de geregistreerde hashes.'],
  ['The files match the local record. This check cannot establish their origin.', 'De bestanden komen overeen met het lokale overzicht. Deze controle kan hun herkomst niet vaststellen.'],
  ['The local installer record could not be checked completely.', 'Het lokale installatieoverzicht kon niet volledig worden gecontroleerd.'],
  ['Review the installer record and modified files before making changes.', 'Bekijk het installatieoverzicht en de gewijzigde bestanden voordat je iets aanpast.'],
  ['The build profile changed and includes fishing watches. Check for intentional edits.', 'Het buildprofiel is gewijzigd en bevat bewaking voor visfuncties. Controleer of deze wijzigingen bewust zijn aangebracht.'],
  ['Review file changes before restoring or replacing anything.', 'Bekijk de bestandswijzigingen voordat je iets herstelt of vervangt.'],
  ['The usual path uses VISE uptime. The fallback clock is unavailable if that value is missing.', 'Normaal gebruikt het script de verstreken tijd van VISE. Als die waarde ontbreekt, is de alternatieve klok niet beschikbaar.'],
  ['If timing fails, ask the author to handle missing uptime without the OS library.', 'Vraag de maker bij tijdproblemen om ontbrekende tijdgegevens zonder de OS-bibliotheek af te handelen.'],
  ['This expression checks for the OS library and clock before using them.', 'Deze expressie controleert vóór gebruik of de OS-bibliotheek en de klok beschikbaar zijn.'],
  ['Keep the guard in place. No timer failure was established.', 'Laat deze controle staan. Er is geen timerfout vastgesteld.'],
  ['Check the value used at runtime if this feature fails.', 'Controleer bij problemen welke waarde tijdens het uitvoeren wordt gebruikt.'],
  ['This expression combines strings. The complete name could not be verified.', 'Deze expressie combineert tekstfragmenten. De volledige naam kon niet worden gecontroleerd.'],
  ['This value is assigned as model data. The checker interpreted it as a game function.', 'Deze waarde is toegewezen als modelgegeven. De controle zag het aan voor een spelfunctie.'],
  ['Only check it against the function catalog if it is used to call a native.', 'Vergelijk deze waarde alleen met de functiecatalogus als deze een spelfunctie aanroept.'],
  ['The named module was not found in the scripts library.', 'De genoemde module ontbreekt in de scriptbibliotheek.'],
  ['Review the mod’s dependencies and the files under scripts/lib.', 'Bekijk de afhankelijkheden van de mod en de bestanden in scripts/lib.'],
  ['The selected VISE SDK does not declare this direct call.', 'Deze directe aanroep is niet gedefinieerd in de geselecteerde VISE SDK.'],
  ['Check which VISE version the script targets.', 'Controleer voor welke VISE-versie dit script is bedoeld.'],
  ['The static checker flagged this expression. Check the surrounding code before making changes.', 'De statische controle markeerde deze expressie. Bekijk de omliggende code voordat je iets wijzigt.'],
  ['Review the author’s requirements and compare with the latest runtime log.', 'Vergelijk de vereisten van de maker met het laatste logboek.'],
  ['VISE installation', 'VISE-installatie'],
  ['Review the selected runner and VISE installation.', 'Controleer de geselecteerde runner en VISE-installatie.'],
  ['VISE configuration', 'VISE-configuratie'],
  ['Compare this setting with the VISE documentation.', 'Vergelijk deze instelling met de VISE-documentatie.'],
  ['Loader compatibility', 'Compatibiliteit van de lader'],
  ['Review the selected provider in Frameworks.', 'Bekijk de gekozen provider in Frameworks.'],
  ['Script dependencies', 'Scriptafhankelijkheden'],
  ['Check installed scripts and their libraries in Installations.', 'Controleer de geïnstalleerde scripts en hun bibliotheken in Installaties.'],
])

export function guidanceNl(value: string) {
  return nl.get(value) ?? value
    .replace(/^Doctor rejected paths in this installer record\. VIsta verified (\d+) Kerosene asset files independently\.$/,
      'Doctor heeft paden in dit installatieoverzicht afgekeurd. VIsta heeft $1 Kerosene-bestanden afzonderlijk gecontroleerd.')
    .replace(/^(\d+) of (\d+) files match the installer’s SHA-256 records, including (\d+) Kerosene assets\.$/,
      '$1 van de $2 bestanden komen overeen met de SHA-256-hashes van het installatieprogramma, waaronder $3 Kerosene-bestanden.')
    .replace(/^The checker saw only part of a name\. Possible matches in the game catalog include (.+)\.$/,
      'De controle zag slechts een deel van een naam. Mogelijke namen uit de spelcatalogus zijn $1.')
    .replace(/^Plugin '([^']+)' is valid PE64 without 'vise_plugin_init', so VISE keeps it loaded as a plain module but does not call it$/,
      'De plug-in ‘$1’ is een geldig PE64-bestand zonder ‘vise_plugin_init’. VISE houdt dit als gewone module geladen en roept het niet zelf aan.')
}

function translate(f: Finding): Finding {
  return { ...f, title: guidanceNl(f.title), detail: guidanceNl(f.detail), action: guidanceNl(f.action) }
}

export function diagnosticsNl(data: Diagnostics): Diagnostics {
  return {
    ...data,
    unavailable: data.unavailable && guidanceNl(data.unavailable),
    doctor: data.doctor && { ...data.doctor, findings: data.doctor.findings.map(translate) },
    scripts: data.scripts.map(s => ({ ...s, findings: s.findings.map(translate) })),
  }
}
