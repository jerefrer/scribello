// Interface strings. French and English; the system language picks one.

import { createContext, useContext, type ReactNode } from "react";

const fr = {
  "app.newTranscription": "Nouvelle transcription",
  "app.glossary": "Glossaire",
  "app.settings": "Réglages",
  "app.transcriptions": "Transcriptions",
  "app.empty": "Vos transcriptions apparaîtront ici.",
  "app.search": "Rechercher",
  "app.noResults": "Aucune transcription ne contient « {q} ».",

  "status.queued": "En attente",
  "status.running": "En cours…",
  "status.failed": "Échec",
  "status.cancelled": "Annulée",
  "status.interrupted": "Interrompue",

  "home.title": "Déposez un enregistrement",
  "home.subtitle": "Glissez un fichier audio ou vidéo ici, ou choisissez-le sur votre ordinateur.",
  "home.choose": "Choisir un fichier",
  "home.formats": "MP3, M4A, WAV, FLAC, OGG, MP4, MOV…",
  "home.private": "Tout reste sur votre ordinateur : rien n'est envoyé sur Internet.",
  "home.dropHere": "Déposez pour transcrire",

  "setup.title": "Bienvenue dans Scribello",
  "setup.body":
    "Scribello transcrit vos enregistrements directement sur votre ordinateur. Pour cela, il a besoin de télécharger une seule fois son modèle de reconnaissance vocale.",
  "setup.accurate": "Précis",
  "setup.accurateHint": "Recommandé. Meilleure orthographe des termes du glossaire.",
  "setup.fast": "Rapide",
  "setup.fastHint": "Environ deux fois plus rapide, un peu moins précis.",
  "setup.download": "Télécharger ({size})",
  "setup.downloading": "Téléchargement… {done} sur {total}",
  "setup.cancel": "Annuler",
  "setup.resume": "Le téléchargement reprendra là où il s'est arrêté.",
  "setup.failed": "Le téléchargement a échoué : {error}",
  "setup.retry": "Réessayer",

  "new.title": "Nouvelle transcription",
  "new.files": "{n} fichiers",
  "new.language": "Langue parlée",
  "new.languageAuto": "Détection automatique",
  "new.speakers": "Personnes qui parlent",
  "new.speakersAuto": "Automatique",
  "new.more": "Plus d'options",
  "new.quality": "Qualité",
  "new.qualityDownload": "téléchargement de {size}",
  "new.glossary": "Utiliser le glossaire",
  "new.glossaryHint": "Aide à reconnaître et à bien orthographier les termes du glossaire.",
  "new.cancel": "Annuler",
  "new.start": "Transcrire",
  "new.preparing": "Préparation du modèle… {pct} %",

  "progress.loadingModel": "Chargement du modèle",
  "progress.readingAudio": "Lecture de l'audio",
  "progress.transcribing": "Transcription",
  "progress.findingSpeakers": "Identification des voix",
  "progress.queued": "En attente : une autre transcription est en cours.",
  "progress.remaining": "Environ {time} restantes",
  "progress.estimating": "Estimation du temps restant…",
  "progress.cancel": "Annuler",
  "progress.preview": "Aperçu en direct",
  "progress.language": "Langue détectée : {language}",

  "failed.title": "La transcription n'a pas abouti",
  "failed.interrupted": "Scribello a été fermé pendant la transcription.",
  "failed.details": "Détails",
  "failed.retry": "Relancer",
  "cancelled.title": "Transcription annulée",
  "delete": "Supprimer",
  "delete.confirm": "Supprimer « {title} » ? Le fichier audio n'est pas supprimé.",
  "delete.yes": "Supprimer",
  "delete.no": "Garder",

  "editor.export": "Exporter",
  "editor.audioMissing": "Le fichier audio est introuvable. Il a peut-être été déplacé.",
  "editor.locate": "Le retrouver…",
  "editor.speaker": "Intervenant {n}",
  "editor.renameSpeaker": "Nom de l'intervenant",
  "editor.renameHint": "Renomme partout dans la transcription.",
  "editor.changeSpeaker": "Attribuer ce paragraphe à",
  "editor.newSpeaker": "Nouvel intervenant",
  "editor.fixed": "Corrigé grâce au glossaire",
  "editor.heard": "entendu « {heard} »",
  "editor.revert": "Rétablir",
  "editor.saved": "Enregistré",
  "editor.find": "Rechercher",
  "editor.replace": "Remplacer par",
  "editor.replaceAll": "Tout remplacer",
  "editor.matches": "{n} résultats",
  "editor.noMatch": "Aucun résultat",
  "editor.more": "Plus d'options",
  "editor.shortcuts": "Raccourcis clavier",

  "shortcuts.everywhere": "Partout, même dans Word",
  "shortcuts.inTranscript": "Dans la transcription",
  "shortcuts.click": "Clic",
  "shortcuts.playFromWord": "Lire à partir d'un mot",
  "shortcuts.placeCursor": "Placer le curseur sans lire",
  "shortcuts.find": "Rechercher et remplacer",
  "shortcuts.change": "Modifier les raccourcis…",

  "player.play": "Lecture",
  "player.pause": "Pause",
  "player.back": "Reculer de {n} s",
  "player.forward": "Avancer de {n} s",
  "player.speed": "Vitesse",
  "player.follow": "Suivre la lecture",

  "export.title": "Exporter",
  "export.word": "Document Word",
  "export.text": "Texte brut",
  "export.srt": "Sous-titres",
  "export.timestamps": "Inclure les horodatages",
  "export.speakers": "Inclure les noms des intervenants",
  "export.done": "Exporté",

  "glossary.title": "Glossaire",
  "glossary.intro":
    "Les termes écrits ici aident Scribello à les reconnaître, puis à les orthographier exactement comme vous les écrivez (diacritiques compris).",
  "glossary.placeholder": "Ajouter un terme, par ex. Dvořák",
  "glossary.add": "Ajouter",
  "glossary.search": "Rechercher",
  "glossary.count": "{n} termes",
  "glossary.priority":
    "Les termes les plus fréquents dans vos transcriptions guident la reconnaissance ; tous servent à corriger l'orthographe.",
  "glossary.import": "Importer une liste…",
  "glossary.importHint": "Un fichier texte, un terme par ligne.",
  "glossary.emptyTitle": "Votre glossaire est vide",
  "glossary.emptyBody":
    "Ajoutez les noms propres, termes techniques ou mots étrangers qui reviennent dans vos enregistrements : Scribello les reconnaîtra mieux et les écrira correctement.",
  "glossary.example": "Essayer avec un exemple : vocabulaire bouddhique ({n} termes)",
  "glossary.used": "vu {n} fois",
  "glossary.remove": "Retirer ce terme",
  "glossary.noMatch": "Aucun terme ne correspond.",
  "glossary.editHint": "Double-cliquez sur un terme pour le modifier.",

  "settings.title": "Réglages",
  "settings.transcription": "Transcription",
  "settings.defaultQuality": "Qualité par défaut",
  "settings.defaultLanguage": "Langue par défaut",
  "settings.playback": "Lecture",
  "settings.skip": "Saut avant / arrière",
  "settings.clickToSeek": "Cliquer sur un mot lance la lecture à cet endroit",
  "settings.shortcuts": "Raccourcis globaux",
  "settings.shortcutsHint": "Tant qu'une transcription est ouverte dans Scribello, ils fonctionnent même quand vous écrivez dans une autre application, comme Word.",
  "settings.playPause": "Lecture / pause",
  "settings.back": "Reculer",
  "settings.forward": "Avancer",
  "settings.record": "Appuyez sur la combinaison…",
  "settings.models": "Modèles",
  "settings.installed": "Installé",
  "settings.notInstalled": "Non installé",
  "settings.download": "Télécharger",
  "settings.interface": "Langue de l'interface",
  "settings.system": "Langue du système",
  "settings.seconds": "{n} s",
  "settings.changeShortcut": "Cliquez pour modifier",

  "lang.auto": "Automatique",
  "lang.fr": "Français",
  "lang.en": "Anglais",
  "lang.pt": "Portugais",
  "lang.es": "Espagnol",
  "lang.de": "Allemand",
  "lang.it": "Italien",
  "lang.nl": "Néerlandais",
  "lang.pl": "Polonais",
  "lang.zh": "Chinois",
  "lang.bo": "Tibétain",

  "unit.gb": "Go",
  "unit.min": "min",
} as const;

export type Key = keyof typeof fr;

const en: Record<Key, string> = {
  "app.newTranscription": "New transcription",
  "app.glossary": "Glossary",
  "app.settings": "Settings",
  "app.transcriptions": "Transcriptions",
  "app.empty": "Your transcriptions will appear here.",
  "app.search": "Search",
  "app.noResults": "No transcription contains “{q}”.",

  "status.queued": "Waiting",
  "status.running": "Transcribing…",
  "status.failed": "Failed",
  "status.cancelled": "Cancelled",
  "status.interrupted": "Interrupted",

  "home.title": "Drop a recording",
  "home.subtitle": "Drag an audio or video file here, or pick one from your computer.",
  "home.choose": "Choose a file",
  "home.formats": "MP3, M4A, WAV, FLAC, OGG, MP4, MOV…",
  "home.private": "Everything stays on your computer: nothing is sent over the Internet.",
  "home.dropHere": "Drop to transcribe",

  "setup.title": "Welcome to Scribello",
  "setup.body":
    "Scribello transcribes your recordings right on your computer. To do so it needs to download its speech recognition model, once.",
  "setup.accurate": "Accurate",
  "setup.accurateHint": "Recommended. Best spelling of glossary terms.",
  "setup.fast": "Fast",
  "setup.fastHint": "About twice as fast, slightly less accurate.",
  "setup.download": "Download ({size})",
  "setup.downloading": "Downloading… {done} of {total}",
  "setup.cancel": "Cancel",
  "setup.resume": "The download will resume where it stopped.",
  "setup.failed": "The download failed: {error}",
  "setup.retry": "Try again",

  "new.title": "New transcription",
  "new.files": "{n} files",
  "new.language": "Spoken language",
  "new.languageAuto": "Detect automatically",
  "new.speakers": "People speaking",
  "new.speakersAuto": "Automatic",
  "new.more": "More options",
  "new.quality": "Quality",
  "new.qualityDownload": "{size} download",
  "new.glossary": "Use the glossary",
  "new.glossaryHint": "Helps recognise and correctly spell glossary terms.",
  "new.cancel": "Cancel",
  "new.start": "Transcribe",
  "new.preparing": "Preparing the model… {pct}%",

  "progress.loadingModel": "Loading the model",
  "progress.readingAudio": "Reading the audio",
  "progress.transcribing": "Transcribing",
  "progress.findingSpeakers": "Telling voices apart",
  "progress.queued": "Waiting: another transcription is running.",
  "progress.remaining": "About {time} left",
  "progress.estimating": "Estimating time left…",
  "progress.cancel": "Cancel",
  "progress.preview": "Live preview",
  "progress.language": "Detected language: {language}",

  "failed.title": "The transcription did not finish",
  "failed.interrupted": "Scribello was closed during the transcription.",
  "failed.details": "Details",
  "failed.retry": "Start again",
  "cancelled.title": "Transcription cancelled",
  delete: "Delete",
  "delete.confirm": "Delete “{title}”? The audio file is not deleted.",
  "delete.yes": "Delete",
  "delete.no": "Keep",

  "editor.export": "Export",
  "editor.audioMissing": "The audio file cannot be found. It may have been moved.",
  "editor.locate": "Find it…",
  "editor.speaker": "Speaker {n}",
  "editor.renameSpeaker": "Speaker name",
  "editor.renameHint": "Renames everywhere in the transcript.",
  "editor.changeSpeaker": "Assign this paragraph to",
  "editor.newSpeaker": "New speaker",
  "editor.fixed": "Corrected by the glossary",
  "editor.heard": "heard “{heard}”",
  "editor.revert": "Revert",
  "editor.saved": "Saved",
  "editor.find": "Find",
  "editor.replace": "Replace with",
  "editor.replaceAll": "Replace all",
  "editor.matches": "{n} matches",
  "editor.noMatch": "No match",
  "editor.more": "More options",
  "editor.shortcuts": "Keyboard shortcuts",

  "shortcuts.everywhere": "Everywhere, even in Word",
  "shortcuts.inTranscript": "In the transcript",
  "shortcuts.click": "Click",
  "shortcuts.playFromWord": "Play from a word",
  "shortcuts.placeCursor": "Place the cursor without playing",
  "shortcuts.find": "Find and replace",
  "shortcuts.change": "Change shortcuts…",

  "player.play": "Play",
  "player.pause": "Pause",
  "player.back": "Back {n} s",
  "player.forward": "Forward {n} s",
  "player.speed": "Speed",
  "player.follow": "Follow playback",

  "export.title": "Export",
  "export.word": "Word document",
  "export.text": "Plain text",
  "export.srt": "Subtitles",
  "export.timestamps": "Include timestamps",
  "export.speakers": "Include speaker names",
  "export.done": "Exported",

  "glossary.title": "Glossary",
  "glossary.intro":
    "Terms written here help Scribello recognise them, then spell them exactly as you write them (diacritics included).",
  "glossary.placeholder": "Add a term, e.g. Dvořák",
  "glossary.add": "Add",
  "glossary.search": "Search",
  "glossary.count": "{n} terms",
  "glossary.priority":
    "The terms most frequent in your transcripts guide recognition; all of them are used to correct spelling.",
  "glossary.import": "Import a list…",
  "glossary.importHint": "A text file, one term per line.",
  "glossary.emptyTitle": "Your glossary is empty",
  "glossary.emptyBody":
    "Add the names, technical terms or foreign words that come up in your recordings: Scribello will recognise them better and spell them correctly.",
  "glossary.example": "Try an example: Buddhist vocabulary ({n} terms)",
  "glossary.used": "seen {n} times",
  "glossary.remove": "Remove this term",
  "glossary.noMatch": "No matching term.",
  "glossary.editHint": "Double-click a term to edit it.",

  "settings.title": "Settings",
  "settings.transcription": "Transcription",
  "settings.defaultQuality": "Default quality",
  "settings.defaultLanguage": "Default language",
  "settings.playback": "Playback",
  "settings.skip": "Skip back / forward",
  "settings.clickToSeek": "Clicking a word plays from there",
  "settings.shortcuts": "Global shortcuts",
  "settings.shortcutsHint": "While a transcript is open in Scribello, they work even when you type in another app, such as Word.",
  "settings.playPause": "Play / pause",
  "settings.back": "Back",
  "settings.forward": "Forward",
  "settings.record": "Press the key combination…",
  "settings.models": "Models",
  "settings.installed": "Installed",
  "settings.notInstalled": "Not installed",
  "settings.download": "Download",
  "settings.interface": "Interface language",
  "settings.system": "System language",
  "settings.seconds": "{n} s",
  "settings.changeShortcut": "Click to change",

  "lang.auto": "Automatic",
  "lang.fr": "French",
  "lang.en": "English",
  "lang.pt": "Portuguese",
  "lang.es": "Spanish",
  "lang.de": "German",
  "lang.it": "Italian",
  "lang.nl": "Dutch",
  "lang.pl": "Polish",
  "lang.zh": "Chinese",
  "lang.bo": "Tibetan",

  "unit.gb": "GB",
  "unit.min": "min",
};

const dictionaries = { fr, en } as const;
export type UiLanguage = keyof typeof dictionaries;

export const SPOKEN_LANGUAGES = ["fr", "en", "pt", "es", "de", "it", "nl", "pl", "zh"] as const;

export function systemLanguage(locale?: string | null): UiLanguage {
  return (locale ?? navigator.language).toLowerCase().startsWith("fr") ? "fr" : "en";
}

export type T = (key: Key, vars?: Record<string, string | number>) => string;

export function makeT(lang: UiLanguage): T {
  const dict = dictionaries[lang] as Record<Key, string>;
  return (key, vars) => {
    let s = dict[key] ?? fr[key] ?? key;
    if (vars) for (const [k, v] of Object.entries(vars)) s = s.replaceAll(`{${k}}`, String(v));
    return s;
  };
}

const I18nContext = createContext<{ t: T; lang: UiLanguage }>({ t: makeT("fr"), lang: "fr" });

export function I18nProvider({ lang, children }: { lang: UiLanguage; children: ReactNode }) {
  return <I18nContext.Provider value={{ t: makeT(lang), lang }}>{children}</I18nContext.Provider>;
}

export const useI18n = () => useContext(I18nContext);
