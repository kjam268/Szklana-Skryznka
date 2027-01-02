import type { AppLanguage } from "../utils/i18n";

export type SettingsTabId = "apis" | "broadcast" | "appearance" | "shortcuts" | "library" | "tutorials" | "about";
export type TutorialCategory = "all" | "getting-started" | "library" | "broadcast" | "maintenance";

export interface LocalizedText {
  en: string;
  fr: string;
}

export interface FlowStageSpec {
  step: string;
  shortLabel: LocalizedText;
  title: LocalizedText;
  where: LocalizedText;
  desc: LocalizedText;
  tutorialId: string;
  accentClass: string;
}

export interface WorkspaceMapItem {
  id: string;
  name: LocalizedText;
  role: LocalizedText;
}

export interface TutorialStepBlock {
  heading?: LocalizedText;
  steps: LocalizedText[];
}

export interface TutorialSpec {
  id: string;
  category: Exclude<TutorialCategory, "all">;
  badge: LocalizedText;
  title: LocalizedText;
  summary: LocalizedText;
  keywords: string;
  intro?: LocalizedText;
  blocks: TutorialStepBlock[];
  tip?: LocalizedText;
  exampleTable?: {
    title: LocalizedText;
    headers: LocalizedText[];
    rows: string[][];
  };
  actionTab?: {
    tab: SettingsTabId;
    label: LocalizedText;
  };
}

export interface FaqItem {
  id: string;
  q: LocalizedText;
  a: LocalizedText;
  actionTab?: {
    tab: SettingsTabId;
    label: LocalizedText;
  };
}

export const L = (text: LocalizedText, lang: AppLanguage): string => text[lang] || text.en;

export const UI_COPY = {
  headerTitle: { en: "Station Guide & Tutorials", fr: "Guide de la Station & Tutoriels" },
  headerSub: {
    en: "How Szklana Skryznka works end-to-end, 13 step-by-step guides, and live shortcuts",
    fr: "Fonctionnement global de Szklana Skryznka, 13 guides détaillés et raccourcis actifs",
  },
  modeOverview: { en: "HOW IT WORKS", fr: "FONCTIONNEMENT" },
  modeGuides: { en: "GUIDES", fr: "TUTORIELS" },
  modeShortcuts: { en: "SHORTCUTS & FAQ", fr: "RACCOURCIS & FAQ" },
  heroBadge: { en: "LOCAL PERSONAL TELEVISION STATION", fr: "STATION TV PERSONNELLE LOCALE" },
  heroMeta: { en: "100% LOCAL · SQLITE + BUNDLED FFMPEG · LAN HLS (:8098)", fr: "100% LOCAL · SQLITE + FFMPEG INTÉGRÉ · HLS LAN (:8098)" },
  heroTitle: {
    en: "Turn Your Local Media Archive Into Living, Scheduled TV Channels",
    fr: "Transformez vos fichiers locaux en véritables chaînes TV programmées",
  },
  heroBody: {
    en: "Unlike on-demand players where you scroll endlessly trying to pick something, Szklana Skryznka (\"Glass Box\") turns your drives into a private multi-channel TV network. Everything runs locally on your machine — no cloud server, no subscription, and once indexed, zero internet required.",
    fr: "Contrairement aux lecteurs à la demande où l'on hésite sans fin, Szklana Skryznka (« Boîte en Verre ») transforme vos disques en réseau TV privé multi-chaînes. Tout tourne localement — sans serveur cloud, sans abonnement, et 100 % hors-ligne une fois la bibliothèque indexée.",
  },
  readinessTitle: { en: "STATION READINESS CHECKLIST", fr: "ÉTAT DE PRÉPARATION DE LA STATION" },
  readinessSub: { en: "Live status of your setup", fr: "État en direct de votre configuration" },
  checkApi: { en: "Metadata API Key", fr: "Clé API Métadonnées" },
  checkFolder: { en: "Watched Media Folder", fr: "Dossier Média Surveillé" },
  checkLibrary: { en: "Library Indexed", fr: "Bibliothèque Indexée" },
  checkChannel: { en: "TV Channel Created", fr: "Chaîne TV Créée" },
  checkOffline: { en: "Offline / Air-Gapped", fr: "Mode Hors-Ligne" },
  configureBtn: { en: "SETUP", fr: "CONFIGURER" },
  readyLabel: { en: "READY", fr: "PRÊT" },
  activeLabel: { en: "ON", fr: "ACTIF" },
  optionalLabel: { en: "OPTIONAL", fr: "OPTIONNEL" },
  flowTitle: { en: "SIGNAL FLOW — FROM DISK TO ON-AIR", fr: "FLUX NATUREL — DU DISQUE À L'ANTENNE" },
  flowStagesLabel: { en: "5 STAGES", fr: "5 ÉTAPES" },
  guideBtn: { en: "GUIDE", fr: "GUIDE" },
  workspacesTitle: { en: "HOW THE 7 WORKSPACES FIT TOGETHER", fr: "COMMENT LES 7 ESPACES S'ARTICULENT" },
  underHoodTitle: { en: "UNDER THE HOOD (ZERO EXTERNAL SERVER)", fr: "SOUS LE CAPOT (ZÉRO SERVEUR EXTERNE)" },
  browseAllBtn: { en: "BROWSE ALL 13 STEP-BY-STEP GUIDES", fr: "PARCOURIR LES 13 GUIDES DÉTAILLÉS" },
  searchPlaceholder: {
    en: "Search guides (e.g. schedule template, VQS, AV1, subtitles, offline, REST, .nfo)…",
    fr: "Filtrer les tutoriels (ex. modèle, VQS, AV1, sous-titres, hors-ligne, REST, .nfo)…",
  },
  expandAll: { en: "EXPAND ALL", fr: "TOUT OUVRIR" },
  collapseAll: { en: "COLLAPSE ALL", fr: "TOUT FERMER" },
  noMatches: { en: "No tutorials match your filter.", fr: "Aucun tutoriel ne correspond à votre recherche." },
  shortcutsTitle: { en: "ACTIVE KEYBOARD SHORTCUTS", fr: "RACCOURCIS CLAVIER ACTIFS" },
  shortcutsSub: {
    en: "Reflects your current custom bindings in real time",
    fr: "Affiche vos touches personnalisées en temps réel",
  },
  customizeShortcuts: { en: "CUSTOMIZE IN SHORTCUTS", fr: "MODIFIER DANS RACCOURCIS" },
  faqTitle: { en: "TROUBLESHOOTING & FREQUENT QUESTIONS", fr: "DÉPANNAGE & QUESTIONS FRÉQUENTES" },
  categories: {
    all: { en: "All", fr: "Tous" },
    "getting-started": { en: "Getting Started", fr: "Démarrage" },
    library: { en: "Library & Metadata", fr: "Bibliothèque & Métadonnées" },
    broadcast: { en: "Scheduling & Broadcast", fr: "Grille & Diffusion" },
    maintenance: { en: "Maintenance & Offline", fr: "Maintenance & Hors-Ligne" },
  } as Record<TutorialCategory, LocalizedText>,
};

export const FLOW_STAGES: FlowStageSpec[] = [
  {
    step: "01",
    shortLabel: { en: "Disk & APIs", fr: "Disque & APIs" },
    title: { en: "Ingest & Enrich", fr: "Importer & Enrichir" },
    where: { en: "Settings → API Keys / Library & DB", fr: "Paramètres → Clés API / Bibliothèque" },
    desc: {
      en: "Add your media folders and API keys. The scanner probes real durations & codecs via bundled FFmpeg, cleans filenames + parent folders, and pulls posters, synopses, and ratings from TMDb, OMDb, TheTVDB, AniList, Wikipedia/Wikidata, or Custom REST APIs.",
      fr: "Ajoutez vos dossiers médias et clés API. Le scanner lit la durée et les codecs réels via FFmpeg intégré, nettoie les noms et dossiers parents, puis récupère affiches, synopsis et notes via TMDb, OMDb, TheTVDB, AniList, Wikipédia/Wikidata ou vos APIs REST personnalisées.",
    },
    tutorialId: "quick-start",
    accentClass: "text-accent",
  },
  {
    step: "02",
    shortLabel: { en: "Library & VQS", fr: "Bibliothèque & VQS" },
    title: { en: "Curate & Verify Quality", fr: "Organiser & Vérifier la Qualité" },
    where: { en: "The Library · Statistics · Database", fr: "Bibliothèque · Statistiques · BDD" },
    desc: {
      en: "Browse Movies, auto-grouped TV Shows, Documentaries, or custom filters. Background analysis scores each file's 0–100 Video Quality Score (VQS) and flags broken or duplicate entries in Statistics → Integrity Audit so you keep the cleanest copy.",
      fr: "Explorez Films, Séries TV regroupées par épisodes, Documentaires ou filtres personnalisés. L'analyse en arrière-plan calcule le score VQS (0–100) et signale les doublons ou fichiers défectueux dans Statistiques → Audit d'Intégrité.",
    },
    tutorialId: "library-filters",
    accentClass: "text-emerald-400",
  },
  {
    step: "03",
    shortLabel: { en: "The Grid", fr: "La Grille" },
    title: { en: "Program Your Channels", fr: "Programmer vos Chaînes" },
    where: { en: "The Grid · Templates", fr: "La Grille · Modèles" },
    desc: {
      en: "Create one or more personal channels (Cinema, Documentaries, Late-Night Sci-Fi…). Drag items onto the 24h timeline, auto-fill days, or stamp reusable Schedule Templates that rotate least-played titles without overwriting locked slots.",
      fr: "Créez une ou plusieurs chaînes (Cinéma, Documentaires, Sci-Fi…). Glissez des programmes sur la grille 24h, remplissez automatiquement vos journées ou appliquez des Modèles de Grille réutilisables privilégiant les titres les moins diffusés.",
    },
    tutorialId: "schedule-templates",
    accentClass: "text-amber-400",
  },
  {
    step: "04",
    shortLabel: { en: "On Air / TV", fr: "Antenne / TV" },
    title: { en: "Broadcast Live (On Air & TV)", fr: "Diffuser en Direct (Antenne & TV)" },
    where: { en: "On Air · Go To TV · LAN :8098", fr: "Antenne · Mode TV · LAN :8098" },
    desc: {
      en: "Tuning in joins the currently scheduled program at its exact live timestamp via the built-in FFmpeg HLS engine, complete with multi-track audio, styled subtitles, confidence-gated Auto-Sync, and a 2-minute program intro strip.",
      fr: "Allumer une chaîne rejoint le programme en cours à sa seconde exacte via le moteur HLS FFmpeg intégré, avec pistes audio multiples, sous-titres stylisés, Auto-Sync intelligent et bandeau d'introduction de 2 minutes.",
    },
    tutorialId: "tv-broadcast",
    accentClass: "text-rose-400",
  },
  {
    step: "05",
    shortLabel: { en: "AV1 & Offline", fr: "AV1 & Hors-Ligne" },
    title: { en: "Maintain & Go Offline", fr: "Optimiser & Passer Hors-Ligne" },
    where: { en: "Settings → Library & DB", fr: "Paramètres → Bibliothèque & BDD" },
    desc: {
      en: "While idle, the optional 10-Bit AV1 converter modernizes legacy DivX/Xvid/MPEG-2 files (preserving originals safely if enabled). Cache all artwork locally and enable Offline / Air-Gapped Mode to run 100% internet-free.",
      fr: "Au repos, le convertisseur AV1 10-bit optionnel modernise les vieux fichiers DivX/Xvid/MPEG-2 (tout en conservant les originaux si activé). Mettez les affiches en cache local puis activez le Mode Hors-Ligne pour fonctionner sans internet.",
    },
    tutorialId: "offline-mode",
    accentClass: "text-sky-400",
  },
];

export const WORKSPACE_MAP: WorkspaceMapItem[] = [
  {
    id: "onair",
    name: { en: "Szklana Skryznka (On Air)", fr: "Szklana Skryznka (Antenne)" },
    role: {
      en: "Live broadcast monitor, channel switcher, Go To TV fullscreen mode, and LAN stream URL.",
      fr: "Moniteur de diffusion en direct, sélecteur de chaînes, mode plein écran TV et URL LAN.",
    },
  },
  {
    id: "library",
    name: { en: "The Library", fr: "Bibliothèque" },
    role: {
      en: "Visual catalog with custom filters, Troubled diagnostics, TV show grouping, VQS badges, and inspector.",
      fr: "Catalogue visuel avec filtres personnalisés, diagnostic Problèmes, séries regroupées, VQS et inspecteur.",
    },
  },
  {
    id: "grid",
    name: { en: "The Grid", fr: "La Grille" },
    role: {
      en: "Multi-channel 24h broadcast scheduler with overnight spillover, auto-fill, and Schedule Templates.",
      fr: "Programmateur 24h multi-chaînes avec report de nuit, remplissage auto et Modèles de Grille.",
    },
  },
  {
    id: "database",
    name: { en: "Database Viewer", fr: "Base de données" },
    role: {
      en: "Spreadsheet-style direct view & inline editing of your local SQLite media catalog.",
      fr: "Vue tableur directe et édition en ligne de votre catalogue SQLite local.",
    },
  },
  {
    id: "health",
    name: { en: "Statistics & Health", fr: "Statistiques & Santé" },
    role: {
      en: "Play counts, genre heatmap, broadcast history timeline, and Integrity Audit duplicate resolver.",
      fr: "Compteurs de diffusion, carte thermique des genres, historique et résolution de doublons.",
    },
  },
  {
    id: "suggestions",
    name: { en: "Smart Suggestions", fr: "Suggestions" },
    role: {
      en: "Curated film recommendations tuned to your library's genre and director profile.",
      fr: "Recommandations de films adaptées aux genres et réalisateurs de votre collection.",
    },
  },
  {
    id: "watchlist",
    name: { en: "Watchlist", fr: "À regarder" },
    role: {
      en: "Personal queue of titles you want to watch or schedule next.",
      fr: "Liste personnelle des titres à regarder ou programmer prochainement.",
    },
  },
];

export const UNDER_THE_HOOD = [
  {
    title: { en: "Local SQLite Index", fr: "Index SQLite Local" },
    body: {
      en: "Stores every file, VQS score, local poster path, channel schedule, template, and watch history in your AppData folder.",
      fr: "Stocke chaque fichier, score VQS, affiche locale, grille, modèle et historique dans votre dossier AppData.",
    },
  },
  {
    title: { en: "Bundled FFmpeg Engine", fr: "Moteur FFmpeg Intégré" },
    body: {
      en: "Handles stream probing, live HLS transcoding with exact timestamp seeking, subtitle extraction, and idle 10-bit AV1 upgrades.",
      fr: "Assure l'analyse des flux, le transcodage HLS en direct, l'extraction de sous-titres et la conversion AV1 10-bit au repos.",
    },
  },
  {
    title: { en: "Built-In LAN Server (:8098)", fr: "Serveur LAN Intégré (:8098)" },
    body: {
      en: "Serves live HLS playlists, styled WebVTT subtitles, and the responsive Web Player to your TV, phone, or tablet on the same network.",
      fr: "Diffuse les flux HLS, sous-titres WebVTT stylisés et le lecteur web sur votre TV, téléphone ou tablette sur le réseau local.",
    },
  },
];

export const TUTORIALS_CATALOG: TutorialSpec[] = [
  // ── GETTING STARTED ──────────────────────────────────────────────
  {
    id: "quick-start",
    category: "getting-started",
    badge: { en: "START HERE", fr: "DÉMARRAGE" },
    title: { en: "5-Minute Quick Start (First Station Setup)", fr: "Démarrage Rapide en 5 Minutes" },
    summary: {
      en: "Configure API keys, connect your media folders, build your first channel, and go On Air.",
      fr: "Configurez vos clés API, ajoutez vos dossiers médias, créez votre première chaîne et lancez la diffusion.",
    },
    keywords: "quick start setup first launch api key tmdb omdb folder scan channel on air",
    blocks: [
      {
        heading: { en: "1. Connect Metadata API Keys", fr: "1. Connecter vos Clés API" },
        steps: [
          {
            en: "Open Settings → API Keys and paste your TMDb key (both the long v4 Read Access Token starting with eyJ… and the 32-char v3 API Key are auto-detected).",
            fr: "Ouvrez Paramètres → Clés API et collez votre clé TMDb (le jeton v4 eyJ… et la clé v3 de 32 caractères sont détectés automatiquement).",
          },
          {
            en: "Optionally add OMDb (IMDb/RT ratings), TheTVDB v4 (documentaries & series), and OpenSubtitles (automatic subtitle downloads). Click TEST then SAVE on each.",
            fr: "Ajoutez si souhaité OMDb (notes IMDb/RT), TheTVDB v4 (documentaires & séries) et OpenSubtitles (sous-titres automatiques). Cliquez sur TEST puis SAVE.",
          },
          {
            en: "Verify the TMDB / OMDB lights at the bottom of the left sidebar turn green (click a light anytime to re-check).",
            fr: "Vérifiez que les voyants TMDB / OMDB en bas de la barre latérale passent au vert (cliquez dessus pour retester).",
          },
        ],
      },
      {
        heading: { en: "2. Add Watched Folders & Scan", fr: "2. Ajouter vos Dossiers Surveillés & Scanner" },
        steps: [
          {
            en: "Go to Settings → Library & DB → Watched Folders and add your Movies / TV / Documentaries paths. Watched folders scan automatically on startup and whenever files change on disk.",
            fr: "Allez dans Paramètres → Bibliothèque & BDD → Dossiers Surveillés et ajoutez vos répertoires. Ils sont scannés automatiquement au démarrage et à chaque modification sur le disque.",
          },
          {
            en: "Open The Library to watch posters, durations, and VQS scores populate in real time.",
            fr: "Ouvrez la Bibliothèque pour voir les affiches, durées et scores VQS apparaître en temps réel.",
          },
        ],
      },
      {
        heading: { en: "3. Create a Channel & Go On Air", fr: "3. Créer une Chaîne & Diffuser" },
        steps: [
          {
            en: "Open The Grid, create a channel (e.g. \"Classic Cinema\"), drag titles onto the timeline or click Auto-Fill / apply a Schedule Template.",
            fr: "Ouvrez La Grille, créez une chaîne (ex. « Cinéma Classique »), glissez des films sur la grille ou appliquez un Modèle.",
          },
          {
            en: "Switch to Szklana Skryznka (On Air) — your channel is live! Click anywhere to unmute, or press Go To TV for fullscreen.",
            fr: "Revenez sur Szklana Skryznka (Antenne) — votre chaîne est en direct ! Cliquez pour activer le son ou lancez Mode TV.",
          },
        ],
      },
    ],
    actionTab: { tab: "apis", label: { en: "OPEN API KEYS", fr: "OUVRIR CLÉS API" } },
  },
  {
    id: "naming-conventions",
    category: "getting-started",
    badge: { en: "NAMING TIPS", fr: "NOMMAGE" },
    title: { en: "Naming Conventions, Documentaries & .nfo Sidecars", fr: "Conventions de Nommage, Documentaires & Fichiers .nfo" },
    summary: {
      en: "How the scanner reads filenames, parent/grandparent folders, X-of-Y miniseries, and .nfo IDs.",
      fr: "Comment le scanner interprète noms de fichiers, dossiers parents, mini-séries X-of-Y et fichiers .nfo.",
    },
    keywords: "naming folder documentary miniseries nfo imdb tmdb tv series episode s01e01 x of y",
    blocks: [
      {
        heading: { en: "Recommended Folder Structures", fr: "Structures de Dossiers Recommandées" },
        steps: [
          {
            en: "Movies: Title (Year)/Title.Year.1080p.mkv — including the 4-digit release year dramatically improves TMDb accuracy.",
            fr: "Films : Titre (Année)/Titre.Année.1080p.mkv — la présence de l'année améliore fortement la précision TMDb.",
          },
          {
            en: "TV & Miniseries: Show Name (TV Series 2005)/01 Episode Title.mkv or Show.S01E01.mkv — both SxxExx and \"03 of 12\" / \"2of5\" patterns are auto-grouped into TV Shows in numeric episode order.",
            fr: "Séries & Mini-séries : Nom (TV Series 2005)/01 Titre.mkv ou Nom.S01E01.mkv — les formats SxxExx et « 03 of 12 » / « 2of5 » sont automatiquement regroupés et triés numériquement.",
          },
          {
            en: "Sidecar .nfo Pinning: Place a tiny .nfo file beside any hard-to-match film containing its TMDb URL (themoviedb.org/movie/901) or IMDb ID (tt0021749) for an instant 100% deterministic match.",
            fr: "Épinglage .nfo : Placez un fichier .nfo à côté d'un titre difficile contenant son URL TMDb (themoviedb.org/movie/901) ou son ID IMDb (tt0021749) pour une correspondance exacte à 100 %.",
          },
        ],
      },
    ],
    tip: {
      en: "If TMDb misses a transliterated or obscure documentary title, the scanner automatically falls back to Wikipedia + Wikidata + TheTVDB.",
      fr: "Si TMDb ne trouve pas un documentaire ou un titre translittéré, le scanner interroge automatiquement Wikipédia, Wikidata et TheTVDB.",
    },
    actionTab: { tab: "library", label: { en: "OPEN LIBRARY & DB", fr: "OUVRIR BIBLIOTHÈQUE" } },
  },

  // ── SCHEDULING & BROADCAST ───────────────────────────────────────
  {
    id: "schedule-templates",
    category: "broadcast",
    badge: { en: "THE GRID", fr: "LA GRILLE" },
    title: { en: "Schedule Templates (The Grid)", fr: "Modèles de Grille (Schedule Templates)" },
    summary: {
      en: "Build reusable daypart blueprints and stamp them onto any channel & day with automatic least-played rotation.",
      fr: "Créez des grilles types réutilisables et appliquez-les en un clic avec rotation automatique des titres les moins diffusés.",
    },
    keywords: "schedule template grid daypart slot block offset duration genre media type rotation apply",
    intro: {
      en: "A Schedule Template is a reusable list of time blocks with media-type filters. Once saved, you can stamp it onto any channel and day with one click.",
      fr: "Un Modèle de Grille est une liste réutilisable de créneaux horaires filtrés par type de média. Une fois créé, appliquez-le sur n'importe quelle chaîne et journée en un clic.",
    },
    blocks: [
      {
        heading: { en: "Step 1 — Create a Template", fr: "Étape 1 — Créer un Modèle" },
        steps: [
          {
            en: "Open The Grid and open the Templates side panel, then click + NEW.",
            fr: "Ouvrez La Grille puis le panneau Templates, et cliquez sur + NEW.",
          },
          {
            en: "Enter a Template name and an optional Description.",
            fr: "Saisissez un nom de modèle et une description optionnelle.",
          },
          {
            en: "Under TIME BLOCKS, configure each block's START (HH:MM), DURATION (HH:MM), and Media Type (Any type, Movie, Episode, or Documentary). Click + ADD BLOCK for additional slots.",
            fr: "Dans TIME BLOCKS, réglez START (HH:MM), DURATION (HH:MM) et le type de média (Any type, Movie, Episode, Documentary). Cliquez sur + ADD BLOCK pour ajouter d'autres créneaux.",
          },
          {
            en: "Click CREATE to save the template to SQLite.",
            fr: "Cliquez sur CREATE pour enregistrer le modèle dans SQLite.",
          },
        ],
      },
      {
        heading: { en: "Step 2 — Apply to Any Channel & Day", fr: "Étape 2 — Appliquer sur une Chaîne & un Jour" },
        steps: [
          {
            en: "Select the target Channel and Day in The Grid (check \"APPLYING TO:\" at the bottom of the Templates panel).",
            fr: "Sélectionnez la Chaîne et le Jour cibles dans La Grille (vérifiez « APPLYING TO: » en bas du panneau).",
          },
          {
            en: "Click APPLY on your template. Existing programming in overlapping slots is never overwritten.",
            fr: "Cliquez sur APPLY. Les créneaux déjà occupés ne sont jamais écrasés.",
          },
          {
            en: "For each free block, Szklana Skryznka automatically picks a matching item with valid duration, prioritizing least-played titles first (play_count ASC) with random tie-breaking, and schedules it using its exact runtime.",
            fr: "Pour chaque bloc libre, Szklana Skryznka sélectionne automatiquement un titre correspondant (durée valide), en priorisant les moins diffusés (play_count ASC) puis place sa durée réelle exacte.",
          },
        ],
      },
    ],
    exampleTable: {
      title: { en: "Example Blueprint — \"Friday Classic & Documentary Night\"", fr: "Exemple — « Soirée Documentaire & Cinéma »" },
      headers: [
        { en: "START", fr: "DÉBUT" },
        { en: "DURATION", fr: "DURÉE" },
        { en: "TYPE", fr: "TYPE" },
        { en: "BEHAVIOR", fr: "COMPORTEMENT" },
      ],
      rows: [
        ["19:00", "1h 00m", "Documentary", "Least-played doc"],
        ["20:30", "2h 15m", "Movie", "Prime-time feature"],
        ["23:00", "2h 00m", "Movie", "Late-night (spills past 06:30 if needed)"],
      ],
    },
    tip: {
      en: "Deleting a template uses two-step confirmation (Trash → CONFIRM?) so you never erase a blueprint by accident.",
      fr: "La suppression demande une double confirmation (Corbeille → CONFIRM?) pour éviter tout effacement accidentel.",
    },
  },
  {
    id: "grid-scheduling",
    category: "broadcast",
    badge: { en: "THE GRID", fr: "LA GRILLE" },
    title: { en: "Multi-Channel Scheduling & Overnight Spillover", fr: "Programmation Multi-Chaînes & Report de Nuit" },
    summary: {
      en: "Manage multiple independent channels, drag-and-drop scheduling, and programs crossing past 06:30.",
      fr: "Gérez plusieurs chaînes indépendantes, le glisser-déposer et les programmes dépassant 06h30.",
    },
    keywords: "grid channel create delete drag drop overnight 06:30 spillover schedule lock",
    blocks: [
      {
        heading: { en: "Managing Channels & Timeline", fr: "Gérer vos Chaînes & la Grille" },
        steps: [
          {
            en: "Create dedicated channels (e.g. Cinema, Documentaries, Anime) — each channel keeps its own isolated schedule and live playout state.",
            fr: "Créez des chaînes dédiées (Cinéma, Documentaires, Anime) — chaque chaîne dispose de sa propre grille et de son état de diffusion isolé.",
          },
          {
            en: "Open the Library Drawer (shortcut L) to drag movies or numerically sorted TV episodes directly onto any time slot.",
            fr: "Ouvrez le tiroir Bibliothèque (raccourci L) pour glisser des films ou épisodes triés directement sur un créneau.",
          },
          {
            en: "Overnight spillover: if a late-night marathon or 9-hour film starts at 23:00 and runs past 06:30, its continuation automatically appears on the next day's morning slots.",
            fr: "Report de nuit : si un film long débute à 23h00 et dépasse 06h30, sa suite apparaît automatiquement dans les créneaux matinaux du lendemain.",
          },
        ],
      },
    ],
    actionTab: { tab: "shortcuts", label: { en: "VIEW GRID SHORTCUTS", fr: "VOIR RACCOURCIS GRILLE" } },
  },
  {
    id: "tv-broadcast",
    category: "broadcast",
    badge: { en: "CONNECT TO TV", fr: "CONNEXION TV" },
    title: {
      en: "How to Connect Szklana Skryznka to a TV (HDMI, AirPlay & Smart TV)",
      fr: "Comment Connecter Szklana Skryznka à une TV (HDMI, AirPlay & Smart TV)",
    },
    summary: {
      en: "Complete step-by-step guide to watching your channels on any TV via HDMI/AirPlay (Go To TV), wireless LAN Web Player (:8098), or an always-on host.",
      fr: "Guide complet étape par étape pour diffuser vos chaînes sur toute TV via HDMI/AirPlay (Go To TV), lecteur web LAN (:8098) ou hôte permanent.",
    },
    keywords: "connect tv hdmi airplay chromecast smart tv fire tv apple tv go to tv broadcast lan web player 8098 firewall caffeinate lid closed",
    intro: {
      en: "Szklana Skryznka includes a built-in broadcast server and a dedicated TV window, so you can connect to any television — wired or wireless — with zero third-party apps.",
      fr: "Szklana Skryznka intègre un serveur de diffusion local et une fenêtre TV dédiée : vous pouvez diffuser sur n'importe quel téléviseur, avec ou sans fil, sans application tierce.",
    },
    blocks: [
      {
        heading: { en: "Method 1 — Direct HDMI Cable or AirPlay / Screen Mirroring (Easiest)", fr: "Méthode 1 — Câble HDMI direct ou AirPlay / Recopie d'écran (Plus simple)" },
        steps: [
          {
            en: "Connect your Mac or PC to your TV with an HDMI cable (or start AirPlay / Screen Mirroring to an Apple TV or AirPlay 2 TV).",
            fr: "Branchez votre Mac ou PC à la TV en HDMI (ou activez AirPlay / Recopie d'écran vers une Apple TV ou TV compatible AirPlay 2).",
          },
          {
            en: "Open Szklana Skryznka (On Air), pick your channel, and click Go To TV to open the dedicated borderless fullscreen TV window.",
            fr: "Ouvrez Szklana Skryznka (Antenne), sélectionnez votre chaîne et cliquez sur Go To TV pour ouvrir la fenêtre TV dédiée plein écran.",
          },
          {
            en: "If using Extended Desktop mode, drag the Go To TV window onto the TV screen and double-click or press Fullscreen. You get the clean channel badge, 2-minute program intro strip, and live audio/subtitle switching.",
            fr: "En bureau étendu, glissez la fenêtre Go To TV sur l'écran TV puis passez en plein écran : vous profitez du badge de chaîne, du bandeau d'intro de 2 min et du changement audio/sous-titres en direct.",
          },
        ],
      },
      {
        heading: { en: "Method 2 — Wireless on Any Smart TV or Streaming Stick (LAN Web Player :8098)", fr: "Méthode 2 — Sans fil sur Smart TV ou Clé TV (Lecteur Web LAN :8098)" },
        steps: [
          {
            en: "Make sure your TV (Samsung, LG WebOS, Android TV / Google TV, Fire TV, Apple TV browser, Xbox/PlayStation, or tablet) is connected to the exact same Wi-Fi or Ethernet router as your computer.",
            fr: "Vérifiez que votre TV (Samsung, LG WebOS, Android/Google TV, Fire TV, console ou tablette) est connectée au même réseau Wi-Fi/Ethernet que votre ordinateur.",
          },
          {
            en: "Look at the local broadcast address shown on the On Air screen (for example: http://192.168.1.42:8098).",
            fr: "Repérez l'adresse locale affichée sur l'écran Antenne (par exemple : http://192.168.1.42:8098).",
          },
          {
            en: "Open your TV's built-in web browser (Samsung Internet, LG Browser, Amazon Silk, Chrome, etc.), enter that exact URL, and bookmark it for one-click access next time.",
            fr: "Ouvrez le navigateur web de votre TV (Samsung Internet, navigateur LG, Silk, Chrome…), saisissez cette adresse exacte et ajoutez-la aux favoris.",
          },
          {
            en: "Click or press OK anywhere on the TV screen once to unmute audio. Use the on-screen overlay to switch channels, audio languages, and subtitles live.",
            fr: "Cliquez ou appuyez sur OK sur l'écran TV une fois pour activer le son. L'interface permet ensuite de changer de chaîne, langue audio et sous-titres en direct.",
          },
        ],
      },
      {
        heading: { en: "Method 3 — Keep Streaming With Laptop Closed (or 24/7)", fr: "Méthode 3 — Continuer à Diffuser Ordinateur Fermé (ou 24h/24)" },
        steps: [
          {
            en: "Laptop lid closed while plugged into power (macOS): run `caffeinate -s` in Terminal (or use an app like Amphetamine) so macOS does not sleep when you close the lid — port 8098 stays alive and your TV keeps playing.",
            fr: "Capot fermé sur secteur (macOS) : lancez `caffeinate -s` dans le Terminal (ou Amphetamine) pour empêcher la mise en veille à la fermeture du capot — le serveur :8098 reste actif.",
          },
          {
            en: "Laptop completely powered off (24/7 station): because the FFmpeg + HLS server runs locally, install Szklana Skryznka on an always-on low-power host on your LAN (such as a Mac mini or mini PC attached to your media drive) and open its http://<host-IP>:8098 URL on your TV.",
            fr: "Ordinateur éteint (station 24h/24) : comme le serveur FFmpeg/HLS tourne en local, installez Szklana Skryznka sur un petit hôte toujours allumé (Mac mini ou mini PC relié à vos disques) et ouvrez son URL http://<IP-hôte>:8098 sur votre TV.",
          },
        ],
      },
    ],
    exampleTable: {
      title: { en: "Quick Connection Comparison", fr: "Comparatif Rapide des Méthodes" },
      headers: [
        { en: "METHOD", fr: "MÉTHODE" },
        { en: "SETUP", fr: "CONNEXION" },
        { en: "BEST FOR", fr: "IDÉAL POUR" },
        { en: "QUALITY", fr: "QUALITÉ" },
      ],
      rows: [
        ["Go To TV (HDMI)", "HDMI cable", "Zero lag, any TV", "Native / Ultra"],
        ["Go To TV (AirPlay)", "macOS Screen Mirror", "Apple TV / AirPlay 2 TV", "High / Ultra"],
        ["LAN Web Player", "http://<IP>:8098", "Smart TV, Fire TV, tablets", "Standard / High"],
      ],
    },
    tip: {
      en: "If your TV cannot reach port 8098, allow incoming connections for Szklana Skryznka in macOS System Settings → Network → Firewall (or Windows Defender Firewall, Private network). On congested Wi-Fi, set HLS quality to Standard in Settings → Broadcast.",
      fr: "Si la TV n'accède pas au port 8098, autorisez Szklana Skryznka dans le pare-feu macOS (Réglages Système → Réseau → Coupe-feu) ou Windows (réseau Privé). En cas de Wi-Fi saturé, réglez la qualité HLS sur Standard dans Paramètres → Diffusion.",
    },
    actionTab: { tab: "broadcast", label: { en: "OPEN BROADCAST SETTINGS", fr: "OUVRIR DIFFUSION" } },
  },
  {
    id: "subtitles-audio",
    category: "broadcast",
    badge: { en: "PLAYBACK", fr: "LECTURE" },
    title: { en: "Subtitles, Audio Tracks & Auto-Sync", fr: "Sous-Titres, Pistes Audio & Auto-Sync" },
    summary: {
      en: "Switch MKV/external subtitles & audio live, nudge timing, use confidence-gated Auto-Sync, and style overlays.",
      fr: "Changez sous-titres MKV/externes et pistes audio en direct, ajustez le décalage, utilisez l'Auto-Sync et personnalisez le style.",
    },
    keywords: "subtitles srt vtt mkv embedded audio language opensubtitles auto sync offset style",
    blocks: [
      {
        heading: { en: "Adding & Switching Tracks", fr: "Ajouter & Changer de Piste" },
        steps: [
          {
            en: "Embedded MKV text subtitles (SRT/ASS/WebVTT) and multi-language audio tracks are detected automatically and switchable live from On Air, Go To TV, and the LAN Web Player.",
            fr: "Les sous-titres texte intégrés aux MKV et pistes audio multiples sont détectés automatiquement et commutables en direct sur tous les lecteurs.",
          },
          {
            en: "To attach external subtitles, open any item in The Library → Inspector to import a local .srt/.vtt file or search OpenSubtitles.",
            fr: "Pour ajouter des sous-titres externes, ouvrez un titre dans la Bibliothèque → Inspecteur pour importer un .srt/.vtt ou chercher sur OpenSubtitles.",
          },
          {
            en: "Fine-tune sync live with -100ms / +100ms / Reset controls (persisted per subtitle track), or let confidence-gated Auto-Sync align external subtitles to the speech envelope automatically.",
            fr: "Ajustez la synchro en direct avec -100ms / +100ms / Reset (mémorisé par piste), ou laissez l'Auto-Sync aligner automatiquement les sous-titres sur la bande-son.",
          },
          {
            en: "Customize global subtitle font size, screen position, color, and background box in Settings → Appearance (italic/HTML tags like <i> are rendered natively).",
            fr: "Personnalisez la taille, position, couleur et fond des sous-titres dans Paramètres → Apparence (les balises <i> sont interprétées nativement).",
          },
        ],
      },
    ],
    actionTab: { tab: "appearance", label: { en: "STYLE SUBTITLES", fr: "STYLISER SOUS-TITRES" } },
  },

  // ── LIBRARY & METADATA ───────────────────────────────────────────
  {
    id: "library-filters",
    category: "library",
    badge: { en: "THE LIBRARY", fr: "BIBLIOTHÈQUE" },
    title: { en: "Library Mastery, Custom Filters & Troubled Items", fr: "Maîtrise de la Bibliothèque, Filtres & Problèmes" },
    summary: {
      en: "Create custom library filters, diagnose red Troubled cards on hover, and fix unmatched titles manually.",
      fr: "Créez vos propres filtres, identifiez la cause des cartes en Problèmes au survol et corrigez un titre manuellement.",
    },
    keywords: "library filter custom troubled red hover reason metadata refresh manual search tv show average vqs",
    blocks: [
      {
        heading: { en: "Organizing & Fixing Cards", fr: "Organiser & Corriger vos Fiches" },
        steps: [
          {
            en: "Tune or create custom filter tabs (by tags, genres, or max duration) in Settings → Library & DB → Library Filters.",
            fr: "Créez ou ajustez vos onglets de filtres personnalisés (par tags, genres ou durée max) dans Paramètres → Bibliothèque & BDD.",
          },
          {
            en: "The red \"Troubled\" filter appears automatically whenever any item has zero duration, missing file path, or broken metadata — hover a card in Troubled view to see the exact reason(s).",
            fr: "Le filtre rouge « Troubled » apparaît uniquement si un média a une durée nulle ou un problème — survolez une carte pour voir la raison exacte.",
          },
          {
            en: "TV shows automatically group episodes in numeric order (E01, E02…) and display the series' average VQS badge on the show card.",
            fr: "Les séries regroupent automatiquement leurs épisodes dans l'ordre numérique (E01, E02…) et affichent le VQS moyen sur la carte de la série.",
          },
          {
            en: "If a film matched the wrong entry, click it in The Library, type a manual title override in the Inspector, and click Refresh Metadata (the complete file path is also displayed unwrapped for easy copy).",
            fr: "Si un film a une mauvaise affiche, ouvrez-le dans l'Inspecteur, saisissez un titre de recherche manuel et cliquez sur Rafraîchir les métadonnées.",
          },
        ],
      },
    ],
    actionTab: { tab: "library", label: { en: "EDIT LIBRARY FILTERS", fr: "ÉDITER FILTRES" } },
  },
  {
    id: "custom-rest-db",
    category: "library",
    badge: { en: "API KEYS", fr: "CLÉS API" },
    title: { en: "Custom REST Metadata Databases (JSON API Builder)", fr: "Bases de Données REST Personnalisées (JSON)" },
    summary: {
      en: "Connect any public or private JSON API (TVMaze, Jikan/MAL, iTunes, or custom endpoints) in 3 steps.",
      fr: "Connectez n'importe quelle API JSON publique ou privée (TVMaze, Jikan/MAL, iTunes…) en 3 étapes.",
    },
    keywords: "custom rest database json api tvmaze jikan itunes path query year auth bearer header ssrf",
    blocks: [
      {
        heading: { en: "3-Step Connection Flow", fr: "Connexion en 3 Étapes" },
        steps: [
          {
            en: "In Settings → API Keys → Custom REST Databases, pick a one-click preset (TVMaze, Jikan / MAL, iTunes Movies) or paste any HTTPS URL containing {query} (and optionally {year}).",
            fr: "Dans Paramètres → Clés API → Custom REST Databases, choisissez un préréglage (TVMaze, Jikan/MAL, iTunes) ou saisissez une URL HTTPS avec {query} (et {year} en option).",
          },
          {
            en: "Map JSON field paths using dot notation — e.g. results.0.title, 0.show.summary, 0.show.image.original.",
            fr: "Associez les champs JSON en notation pointée — ex. results.0.title, 0.show.summary, 0.show.image.original.",
          },
          {
            en: "Set auth (None, Bearer Token, Custom Header, or Query Param), then click TEST with a sample title to inspect the parsed poster, year, and synopsis before saving.",
            fr: "Choisissez l'authentification (Aucune, Bearer, En-tête ou Paramètre), puis cliquez sur TEST avec un titre d'essai avant d'enregistrer.",
          },
        ],
      },
    ],
    tip: {
      en: "Only public https:// endpoints are permitted (private LAN/loopback IPs are blocked by SSRF protection).",
      fr: "Seules les URL publiques https:// sont autorisées (les adresses LAN/loopback sont bloquées par protection SSRF).",
    },
    actionTab: { tab: "apis", label: { en: "OPEN REST BUILDER", fr: "OUVRIR CONSTRUCTEUR REST" } },
  },
  {
    id: "vqs-explained",
    category: "library",
    badge: { en: "QUALITY", fr: "QUALITÉ" },
    title: { en: "Video Quality Score (VQS) Explained", fr: "Comprendre le Score de Qualité Vidéo (VQS)" },
    summary: {
      en: "How the unified 0–100 score grades resolution, codec efficiency, bitrate, 10-bit/HDR, audio, and visual metrics.",
      fr: "Comment le score unifié 0–100 évalue résolution, codec, débit, 10-bit/HDR, audio et métriques visuelles.",
    },
    keywords: "vqs video quality score bitrate codec resolution hdr 10bit vmaf loudness poor good reference",
    blocks: [
      {
        heading: { en: "Two-Pass Scoring Pipeline", fr: "Analyse en Deux Passes" },
        steps: [
          {
            en: "Pass 1 (Instant): Probed via bundled FFmpeg — evaluates resolution (SD/720p/1080p/4K), codec efficiency (AV1/HEVC/H.264 vs legacy DivX/MPEG-2), bitrate-per-pixel, frame rate, 10-bit/HDR, and audio channels.",
            fr: "Passe 1 (Instantanée) : Analysée via FFmpeg intégré — évalue résolution (SD/720p/1080p/4K), efficacité du codec (AV1/HEVC/H.264 vs DivX/MPEG-2), débit, fluidité, 10-bit/HDR et canaux audio.",
          },
          {
            en: "Pass 2 (Idle Deep Check): Samples video frames for blur/blocking & EBU R128 loudness when the station is idle, updating the unified 0–100 score in both the Library card and Inspector.",
            fr: "Passe 2 (Analyse approfondie au repos) : Échantillonne la netteté/artefacts et la sonie EBU R128 au repos, en mettant à jour le score unifié 0–100 partout.",
          },
          {
            en: "Tiers: 85–100% Reference · 65–84% Good · 45–64% Fair · <45% Poor/Legacy.",
            fr: "Niveaux : 85–100 % Référence · 65–84 % Bon · 45–64 % Correct · <45 % Faible/Ancien.",
          },
        ],
      },
    ],
  },

  // ── MAINTENANCE & OFFLINE ────────────────────────────────────────
  {
    id: "auto-rename",
    category: "maintenance",
    badge: { en: "LIBRARY & DB", fr: "BIBLIOTHÈQUE" },
    title: { en: "Automatic File Renaming Templates", fr: "Renommage Automatique par Modèles" },
    summary: {
      en: "Standardize filenames across your drives with a safe dry-run preview that keeps SQLite paths in sync.",
      fr: "Uniformisez vos noms de fichiers avec un aperçu à blanc sécurisé qui maintient SQLite synchronisé.",
    },
    keywords: "rename renaming template filename token title year resolution codec preview",
    blocks: [
      {
        heading: { en: "Safe Dry-Run Workflow", fr: "Procédure Sécurisée avec Aperçu" },
        steps: [
          {
            en: "Open Settings → Library & DB → Automatic File Renaming and pick a preset template such as {Title} ({Year}).{ext} or {Title} ({Year}) [{Resolution}].{ext}.",
            fr: "Ouvrez Paramètres → Bibliothèque & BDD → Renommage Automatique et choisissez un modèle comme {Title} ({Year}).{ext} ou {Title} ({Year}) [{Resolution}].{ext}.",
          },
          {
            en: "Click PREVIEW RENAME to review every old → new filename without modifying anything on disk.",
            fr: "Cliquez sur PREVIEW RENAME pour vérifier chaque changement sans rien modifier sur le disque.",
          },
          {
            en: "Click APPLY to rename ready files and update SQLite atomically (conflicts and unchanged files are skipped automatically).",
            fr: "Cliquez sur APPLY pour renommer les fichiers prêts et mettre à jour SQLite atomiquement (les conflits sont ignorés).",
          },
        ],
      },
    ],
    actionTab: { tab: "library", label: { en: "OPEN AUTO-RENAME", fr: "OUVRIR RENOMMAGE" } },
  },
  {
    id: "av1-converter",
    category: "maintenance",
    badge: { en: "LIBRARY & DB", fr: "BIBLIOTHÈQUE" },
    title: { en: "Idle 10-Bit AV1 Legacy Converter", fr: "Convertisseur AV1 10-Bit au Repos" },
    summary: {
      en: "Quietly modernize DivX, Xvid, MPEG-2, WMV, and FLV files into 10-bit AV1 while preserving originals if desired.",
      fr: "Modernisez automatiquement DivX, Xvid, MPEG-2, WMV et FLV en AV1 10-bit tout en conservant les originaux si souhaité.",
    },
    keywords: "av1 convert legacy codec divx xvid mpeg2 keep original file idle",
    blocks: [
      {
        heading: { en: "How It Works Safely", fr: "Fonctionnement Sécurisé" },
        steps: [
          {
            en: "Enable Idle 10-Bit AV1 Legacy Converter in Settings → Library & DB. Only legacy codecs (DivX, Xvid, MPEG-1/2, WMV, FLV, VP6, H.263, Theora) are targeted — modern H.264, HEVC, VP9, and AV1 files are never touched.",
            fr: "Activez le convertisseur AV1 10-bit dans Paramètres → Bibliothèque & BDD. Seuls les anciens codecs (DivX, Xvid, MPEG-1/2, WMV, FLV…) sont ciblés — H.264, HEVC, VP9 et AV1 ne sont jamais ré-encodés.",
          },
          {
            en: "Zero broadcast interference: encoding only runs when no live HLS stream or scan is active, and yields immediately if you start watching.",
            fr: "Zéro impact sur la diffusion : l'encodage ne tourne qu'au repos et s'interrompt immédiatement dès qu'une diffusion démarre.",
          },
          {
            en: "Keep Original File (ON by default): writes .av1.mkv alongside the original and leaves the legacy file untouched as a backup. Future scans automatically skip the archived legacy sibling so you never get duplicates or re-encode loops.",
            fr: "Conserver l'original (activé par défaut) : crée .av1.mkv à côté du fichier d'origine sans le supprimer. Les scans suivants ignorent automatiquement l'ancien fichier archivé.",
          },
        ],
      },
    ],
    actionTab: { tab: "library", label: { en: "CONFIGURE AV1", fr: "CONFIGURER AV1" } },
  },
  {
    id: "integrity-audit",
    category: "maintenance",
    badge: { en: "STATISTICS", fr: "STATISTIQUES" },
    title: { en: "Integrity Audit & Duplicate Resolution", fr: "Audit d'Intégrité & Résolution de Doublons" },
    summary: {
      en: "Inspect duplicate title cards side-by-side, spot sample clips, and pick the exact file to keep before merging.",
      fr: "Comparez les doublons côte à côte, repérez les extraits sample et choisissez le fichier exact à conserver avant fusion.",
    },
    keywords: "integrity audit duplicate merge sample clip vqs checksum health statistics",
    blocks: [
      {
        heading: { en: "Reviewing & Merging Duplicates", fr: "Vérifier & Fusionner des Doublons" },
        steps: [
          {
            en: "Open Statistics → Integrity Audit to review Duplicate Checksums and Duplicate Title Cards.",
            fr: "Ouvrez Statistiques → Audit d'Intégrité pour consulter les empreintes en double et les titres en double.",
          },
          {
            en: "Click any duplicate title row to expand all copies side-by-side (VQS, resolution, codec, duration, file size, subtitle count, and full file path).",
            fr: "Cliquez sur une ligne pour déplier toutes les copies côte à côte (VQS, résolution, codec, durée, taille, sous-titres et chemin complet).",
          },
          {
            en: "Torrent/scene sample clips (e.g. .sample.avi) are automatically badged SAMPLE CLIP and ranked below full-length files.",
            fr: "Les extraits (.sample.avi) sont automatiquement marqués SAMPLE CLIP et classés derrière les fichiers complets.",
          },
          {
            en: "Click any copy card to override which copy is marked KEEP (SELECTED), then click MERGE to migrate watch history & subtitles onto your chosen copy.",
            fr: "Cliquez sur n'importe quelle carte pour choisir celle à garder (KEEP SELECTED), puis cliquez sur MERGE pour fusionner l'historique et les sous-titres.",
          },
        ],
      },
    ],
  },
  {
    id: "offline-mode",
    category: "maintenance",
    badge: { en: "AIR-GAPPED", fr: "HORS-LIGNE" },
    title: { en: "Offline / Air-Gapped Mode & Local Artwork", fr: "Mode Hors-Ligne & Cache d'Affiches Local" },
    summary: {
      en: "Run Szklana Skryznka 100% internet-free once your library metadata and posters are established.",
      fr: "Faites tourner Szklana Skryznka 100 % sans internet une fois votre bibliothèque établie.",
    },
    keywords: "offline air-gapped internet free cache posters backdrops local artwork",
    blocks: [
      {
        heading: { en: "Going 100% Internet-Free", fr: "Passer en Mode 100 % Hors-Ligne" },
        steps: [
          {
            en: "Finish scanning your media folders and fetching posters/subtitles while connected.",
            fr: "Terminez le scan de vos dossiers et la récupération des affiches/sous-titres en ligne.",
          },
          {
            en: "In Settings → Library & DB, click CACHE ALL ARTWORK LOCALLY to store every remaining remote poster & backdrop in your local AppData folder.",
            fr: "Dans Paramètres → Bibliothèque & BDD, cliquez sur CACHE ALL ARTWORK LOCALLY pour stocker toutes les affiches et fonds localement.",
          },
          {
            en: "Toggle Offline / Air-Gapped Mode ON. All outbound API requests, updater checks, and sidebar pings stop completely while playback, scheduling, and local scanning continue normally.",
            fr: "Activez le Mode Hors-Ligne. Toutes les requêtes réseau externes s'arrêtent totalement tandis que la lecture, la grille et le scan local continuent normalement.",
          },
        ],
      },
    ],
    actionTab: { tab: "library", label: { en: "OPEN OFFLINE MODE", fr: "OUVRIR MODE HORS-LIGNE" } },
  },
];

export const FAQ_ITEMS: FaqItem[] = [
  {
    id: "logs",
    q: { en: "Where can I find diagnostic logs if something goes wrong?", fr: "Où trouver les journaux de diagnostic en cas de bug ?" },
    a: {
      en: "Open Settings → About → Diagnostic Logs and click OPEN LOGS FOLDER (opens szklana.log with automatic 5 MB rotation) or COPY RECENT LOGS to paste straight into a bug report.",
      fr: "Ouvrez Paramètres → À propos → Journaux de diagnostic et cliquez sur OPEN LOGS FOLDER (szklana.log, rotation automatique 5 Mo) ou COPY RECENT LOGS.",
    },
    actionTab: { tab: "about", label: { en: "OPEN DIAGNOSTIC LOGS", fr: "OUVRIR JOURNAUX" } },
  },
  {
    id: "troubled",
    q: { en: "Why does a movie appear in the red Troubled filter?", fr: "Pourquoi un film apparaît-il dans le filtre rouge Troubled ?" },
    a: {
      en: "A card enters Troubled if its probed file duration is 0, its file path is missing on disk, or core metadata failed. Hover the card inside the Troubled filter to read the exact reason(s).",
      fr: "Une fiche apparaît en Troubled si sa durée analysée est 0, si le fichier est introuvable ou si les métadonnées ont échoué. Survolez la carte pour lire la cause exacte.",
    },
  },
  {
    id: "wrong-poster",
    q: { en: "A movie matched the wrong poster — how do I fix just that item?", fr: "Un film a la mauvaise affiche — comment corriger uniquement ce titre ?" },
    a: {
      en: "Click the movie in The Library, enter the exact title (or IMDb/TMDb ID) in the Inspector's search override field, and click Refresh Metadata. You can also drop a .nfo file with the TMDb URL next to the video.",
      fr: "Cliquez sur le film dans la Bibliothèque, saisissez le titre exact (ou ID IMDb/TMDb) dans l'Inspecteur et cliquez sur Rafraîchir les métadonnées. Un fichier .nfo avec l'URL TMDb fonctionne aussi.",
    },
  },
  {
    id: "backup",
    q: { en: "How do I back up my channels, schedules, and library database?", fr: "Comment sauvegarder mes chaînes, grilles et ma base de données ?" },
    a: {
      en: "Quit the app and copy your AppData folder (macOS: ~/Library/Application Support/com.george.szklana-skryznka/ — containing szklana_skryznka.db and posters/). Restoring it brings back every channel, schedule, template, and cached poster.",
      fr: "Quittez l'application et copiez votre dossier AppData (macOS : ~/Library/Application Support/com.george.szklana-skryznka/ — contenant szklana_skryznka.db et posters/).",
    },
    actionTab: { tab: "about", label: { en: "OPEN ABOUT TAB", fr: "OUVRIR À PROPOS" } },
  },
];
