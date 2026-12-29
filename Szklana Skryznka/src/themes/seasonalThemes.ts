import { invoke } from "@tauri-apps/api/core";

export interface SeasonalPalette {
  /** Space-separated RGB triplets for Tailwind rgb(var(--color-*) / <alpha-value>) */
  background: string;
  panel: string;
  accent: string;
  onair: string;
  border: string;
  /** Hex previews for UI swatches */
  swatches: [string, string, string];
}

export interface ArtworkCredit {
  artist: string;
  title: string;
  date: string;
  museum: string;
}

export interface SeasonalTheme {
  id: string;
  name: string;
  region: string;
  emoji: string;
  dateLabel: string;
  shortBlurb: string;
  details: string;
  artwork: ArtworkCredit;
  palette: SeasonalPalette;
  /** Returns true if this celebration falls on the given local calendar date */
  matchesDate: (date: Date) => boolean;
}

export const DEFAULT_STUDIO_PALETTE: SeasonalPalette = {
  background: "17 24 39",   // #111827
  panel: "31 41 55",        // #1F2937
  accent: "6 182 212",      // #06B6D4
  onair: "249 115 22",      // #F97316
  border: "55 65 81",       // #374151
  swatches: ["#111827", "#06B6D4", "#F97316"],
};

// ── Date Helpers ──────────────────────────────────────────────────────────────

function toMd(date: Date): [number, number] {
  return [date.getMonth() + 1, date.getDate()];
}

function toYmd(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function inDateRange(date: Date, startYmd: string, endYmd: string): boolean {
  const cur = toYmd(date);
  return cur >= startYmd && cur <= endYmd;
}

function matchesFixed(date: Date, month: number, days: number[]): boolean {
  const [m, d] = toMd(date);
  return m === month && days.includes(d);
}

function matchesYearMap(date: Date, table: Record<number, [number, number] | [number, number][]>): boolean {
  const entry = table[date.getFullYear()];
  if (!entry) return false;
  const [m, d] = toMd(date);
  if (Array.isArray(entry[0])) {
    return (entry as [number, number][]).some(([em, ed]) => em === m && ed === d);
  }
  const [em, ed] = entry as [number, number];
  return em === m && ed === d;
}

function isUsThanksgiving(date: Date): boolean {
  // 4th Thursday of November
  if (date.getMonth() !== 10) return false; // November is 10
  if (date.getDay() !== 4) return false;    // Thursday is 4
  const day = date.getDate();
  return day >= 22 && day <= 28;
}

function isLeapYear(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

// ── Astronomical / Lunisolar Lookup Tables (2026–2035) ───────────────────────

const CHINESE_NEW_YEAR_DATES: Record<number, [number, number]> = {
  2026: [2, 17], 2027: [2, 6], 2028: [1, 26], 2029: [2, 13], 2030: [2, 3],
  2031: [1, 23], 2032: [2, 11], 2033: [1, 31], 2034: [2, 19], 2035: [2, 8],
};

const HOLI_DATES: Record<number, [number, number]> = {
  2026: [3, 4], 2027: [3, 22], 2028: [3, 11], 2029: [3, 1], 2030: [3, 20],
  2031: [3, 9], 2032: [3, 27], 2033: [3, 16], 2034: [3, 5], 2035: [3, 24],
};

const EID_AL_FITR_DATES: Record<number, [number, number]> = {
  2026: [3, 20], 2027: [3, 9], 2028: [2, 26], 2029: [2, 14], 2030: [2, 4],
  2031: [1, 24], 2032: [1, 14], 2033: [1, 2], 2034: [12, 12], 2035: [12, 1],
};

const VESAK_POYA_DATES: Record<number, [number, number]> = {
  2026: [5, 30], 2027: [5, 20], 2028: [5, 23], 2029: [5, 12], 2030: [5, 2],
  2031: [5, 21], 2032: [5, 10], 2033: [5, 29], 2034: [5, 18], 2035: [5, 7],
};

const MATARIKI_DATES: Record<number, [number, number]> = {
  2026: [7, 10], 2027: [6, 25], 2028: [7, 14], 2029: [7, 6], 2030: [6, 21],
  2031: [7, 11], 2032: [7, 2], 2033: [6, 24], 2034: [7, 7], 2035: [6, 29],
};

const MID_AUTUMN_DATES: Record<number, [number, number]> = {
  2026: [9, 25], 2027: [9, 15], 2028: [10, 3], 2029: [9, 22], 2030: [9, 12],
  2031: [10, 1], 2032: [9, 19], 2033: [9, 8], 2034: [9, 27], 2035: [9, 16],
};

const KUKUR_TIHAR_DATES: Record<number, [number, number]> = {
  2026: [11, 8], 2027: [10, 28], 2028: [10, 17], 2029: [11, 4], 2030: [10, 25],
  2031: [11, 13], 2032: [11, 1], 2033: [10, 22], 2034: [11, 9], 2035: [10, 29],
};

const DIWALI_DATES: Record<number, [number, number]> = {
  2026: [11, 8], 2027: [10, 29], 2028: [10, 17], 2029: [11, 5], 2030: [10, 26],
  2031: [11, 14], 2032: [11, 2], 2033: [10, 23], 2034: [11, 10], 2035: [10, 30],
};

const HANUKKAH_RANGES: Record<number, [string, string]> = {
  2026: ["2026-12-04", "2026-12-12"],
  2027: ["2027-12-24", "2028-01-01"],
  2028: ["2028-12-12", "2028-12-20"],
  2029: ["2029-12-01", "2029-12-09"],
  2030: ["2030-12-20", "2030-12-28"],
  2031: ["2031-12-09", "2031-12-17"],
  2032: ["2032-11-27", "2032-12-05"],
  2033: ["2033-12-16", "2033-12-24"],
  2034: ["2034-12-06", "2034-12-14"],
  2035: ["2035-12-25", "2036-01-02"],
};

// ── All 21 Global Celebrations ───────────────────────────────────────────────

export const SEASONAL_THEMES: SeasonalTheme[] = [
  {
    id: "chinese_new_year",
    name: "Chinese New Year",
    region: "East Asia",
    emoji: "🏮",
    dateLabel: "Lunar New Year (Jan–Feb)",
    shortBlurb: "Spring Festival celebrating family reunions, renewal, and good fortune under red lanterns.",
    details: "Observed at the first new moon of the lunisolar calendar across China and East Asia, Lunar New Year centers on the reunion dinner (Nian Ye Fan), honoring ancestors, exchanging red envelopes for blessings, and sweeping away the old year to welcome renewal and harmony.",
    artwork: { artist: "Gao Fenghan", title: "Plum Blossoms and Peonies", date: "1741", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "26 11 14",
      panel: "43 18 22",
      accent: "245 158 11",
      onair: "239 68 68",
      border: "92 34 40",
      swatches: ["#1A0B0E", "#F59E0B", "#EF4444"],
    },
    matchesDate: (d) => matchesYearMap(d, CHINESE_NEW_YEAR_DATES),
  },
  {
    id: "holi",
    name: "Holi",
    region: "India & South Asia",
    emoji: "🎨",
    dateLabel: "March Full Moon",
    shortBlurb: "Festival of Colors welcoming spring with music, forgiveness, and joyful unity across communities.",
    details: "Celebrated on the full moon of Phalguna across India, Nepal, and the global diaspora, Holi marks the arrival of spring and the triumph of good over evil. People gather in streets and courtyards to share sweets, music, and vibrant colored powders (gulal), dissolving social barriers and mending relationships.",
    artwork: { artist: "Pahari School, Northern India", title: "Spring Festival of Holi", date: "c. 1790", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "20 13 36",
      panel: "34 22 58",
      accent: "236 72 153",
      onair: "250 204 21",
      border: "76 42 110",
      swatches: ["#140D24", "#EC4899", "#FACC15"],
    },
    matchesDate: (d) => matchesYearMap(d, HOLI_DATES),
  },
  {
    id: "eid_al_fitr",
    name: "Eid al-Fitr",
    region: "Middle East & Global Islamic World",
    emoji: "🌙",
    dateLabel: "1 Shawwal (Lunar)",
    shortBlurb: "Festival of Breaking the Fast — gratitude, charity, forgiveness, and gathering with loved ones.",
    details: "Marking the end of Ramadan on the first day of Shawwal, Eid al-Fitr begins with charitable giving (Zakat al-Fitr) so every household can join the feast. Families, friends, and neighbors gather for morning prayers, sweet dishes, and warm wishes of peace (Eid Mubarak).",
    artwork: { artist: "Ottoman Iznik Master", title: "Mosque Lamp", date: "1585–95", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "10 24 21",
      panel: "17 40 35",
      accent: "234 179 8",
      onair: "52 211 153",
      border: "32 74 62",
      swatches: ["#0A1815", "#EAB308", "#34D399"],
    },
    matchesDate: (d) => matchesYearMap(d, EID_AL_FITR_DATES),
  },
  {
    id: "nowruz",
    name: "Nowruz",
    region: "Iran, Central Asia & Caucasus",
    emoji: "🌿",
    dateLabel: "Mar 20–21 (Vernal Equinox)",
    shortBlurb: "3,000-year-old Spring New Year celebrating rebirth, nature, and peace at the vernal equinox.",
    details: "Meaning 'New Day', Nowruz has been celebrated for over three millennia across Iran, Central Asia, the Caucasus, and the Balkans at the exact astronomical moment of the vernal equinox. Households prepare the symbolic Haft-Sin table, visit elders, and welcome the renewal of nature and community.",
    artwork: { artist: "Mir Musavvir", title: "Folio from the Shah-nama (Book of Kings)", date: "1520–37", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "12 26 23",
      panel: "20 41 36",
      accent: "16 185 129",
      onair: "45 212 191",
      border: "34 72 64",
      swatches: ["#0C1A17", "#10B981", "#2DD4BF"],
    },
    matchesDate: (d) => matchesFixed(d, 3, [20, 21]),
  },
  {
    id: "hanami",
    name: "Hanami",
    region: "Japan",
    emoji: "🌸",
    dateLabel: "Apr 1–7 (Sakura Peak)",
    shortBlurb: "Gathering beneath blooming cherry blossoms to appreciate fleeting beauty and spring togetherness.",
    details: "Literally 'flower viewing', Hanami is Japan's cherished spring tradition of picnicking under sakura (cherry blossom) trees with family, friends, and coworkers. The brief bloom inspires mono no aware — a shared gratitude for life's fleeting beauty and the joy of being present together.",
    artwork: { artist: "Utagawa Hiroshige", title: "Cherry Blossom Viewing at the Temple on Mt. Suribachi", date: "after 1850", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "25 18 27",
      panel: "38 28 42",
      accent: "244 114 182",
      onair: "251 207 232",
      border: "72 52 78",
      swatches: ["#19121B", "#F472B6", "#FBCFE8"],
    },
    matchesDate: (d) => matchesFixed(d, 4, [1, 2, 3, 4, 5, 6, 7]),
  },
  {
    id: "songkran",
    name: "Songkran",
    region: "Thailand, Laos, Cambodia & Myanmar",
    emoji: "💧",
    dateLabel: "Apr 13–15",
    shortBlurb: "Southeast Asian New Year honoring elders with scented water blessings and joyful renewal.",
    details: "Celebrated in mid-April across Thailand, Laos, Cambodia, and Myanmar, Songkran marks the traditional solar New Year. Communities begin by pouring jasmine-scented water over the hands of elders for blessings and respect, followed by lively street water festivals symbolizing washing away misfortune.",
    artwork: { artist: "Tao Hong", title: "Clouds Visiting a Mountain Retreat", date: "1633", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "10 25 32",
      panel: "16 40 52",
      accent: "34 211 238",
      onair: "251 191 36",
      border: "28 72 90",
      swatches: ["#0A1920", "#22D3EE", "#FBBF24"],
    },
    matchesDate: (d) => matchesFixed(d, 4, [13, 14, 15]),
  },
  {
    id: "vesak_poya",
    name: "Vesak Poya",
    region: "Sri Lanka & Buddhist World",
    emoji: "🪷",
    dateLabel: "May Full Moon",
    shortBlurb: "Full-moon day of compassion, mindfulness, and glowing paper lanterns celebrating peace.",
    details: "Observed on the May full moon in Sri Lanka and across the Buddhist world, Vesak Poya commemorates the birth, enlightenment, and passing of the Buddha. Streets glow with handmade paper lanterns (Vesak koodu), while communities offer free meals (dansal) and practice kindness to all living beings.",
    artwork: { artist: "Zhao Guangfu", title: "Royalty Worshiping the Buddha", date: "10th century", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "22 20 31",
      panel: "35 31 48",
      accent: "251 191 36",
      onair: "199 210 254",
      border: "64 56 88",
      swatches: ["#16141F", "#FBBF24", "#C7D2FE"],
    },
    matchesDate: (d) => matchesYearMap(d, VESAK_POYA_DATES),
  },
  {
    id: "noc_kupaly",
    name: "Noc Kupały / Midsummer",
    region: "Poland, Slavic & Nordic Europe",
    emoji: "🔥",
    dateLabel: "Jun 21–24 (Summer Solstice)",
    shortBlurb: "Shortest night of the year — bonfires, flower wreaths on water, and songs of light and unity.",
    details: "Celebrated across Poland (Noc Kupały / Sobótka), Slavic lands, and the Nordics around the summer solstice, this ancient night honors fire, water, and the peak of sunlight. Communities weave wildflower crowns, float candlelit wreaths down rivers, sing around bonfires, and search for the mythical fern flower.",
    artwork: { artist: "Caspar David Friedrich", title: "Woodland Twilight Study", date: "1803", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "14 23 18",
      panel: "24 38 30",
      accent: "245 158 11",
      onair: "74 222 128",
      border: "46 72 56",
      swatches: ["#0E1712", "#F59E0B", "#4ADE80"],
    },
    matchesDate: (d) => matchesFixed(d, 6, [21, 22, 23, 24]),
  },
  {
    id: "inti_raymi",
    name: "Inti Raymi",
    region: "Peru & Andean South America",
    emoji: "☀️",
    dateLabel: "Jun 24 (Andean Solstice)",
    shortBlurb: "Festival of the Sun giving gratitude to Inti and Pachamama for the harvest and return of light.",
    details: "Held in Cusco and across the Andes on June 24, Inti Raymi is the historic Inca celebration of the Southern Hemisphere winter solstice. Through traditional music, dance, and ceremonial offerings, communities give thanks to the Sun (Inti) and Mother Earth (Pachamama) for the harvest and the lengthening days ahead.",
    artwork: { artist: "Frederic Edwin Church", title: "Twilight in the Wilderness", date: "1860", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "26 17 12",
      panel: "42 28 20",
      accent: "250 204 21",
      onair: "234 88 12",
      border: "84 52 34",
      swatches: ["#1A110C", "#FACC15", "#EA580C"],
    },
    matchesDate: (d) => matchesFixed(d, 6, [24]),
  },
  {
    id: "matariki",
    name: "Matariki",
    region: "Aotearoa / New Zealand",
    emoji: "✨",
    dateLabel: "Late Jun – Mid Jul (Pleiades Rising)",
    shortBlurb: "Māori New Year beneath the Matariki star cluster — remembrance, celebration, and shared future.",
    details: "Marked by the midwinter rising of the Matariki (Pleiades) star cluster in Aotearoa / New Zealand, Matariki is a time to remember those who have passed, celebrate the present with shared kai (feasts) and storytelling, and look ahead together to the coming year.",
    artwork: { artist: "Salvator Rosa", title: "Nocturne: Night", date: "c. 1645–49", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "9 17 31",
      panel: "17 30 51",
      accent: "56 189 248",
      onair: "167 139 250",
      border: "34 56 92",
      swatches: ["#09111F", "#38BDF8", "#A78BFA"],
    },
    matchesDate: (d) => matchesYearMap(d, MATARIKI_DATES),
  },
  {
    id: "bastille_day",
    name: "Bastille Day",
    region: "France",
    emoji: "🎆",
    dateLabel: "Jul 14",
    shortBlurb: "Fête Nationale celebrating liberty, equality, and fraternity with music and summer fireworks.",
    details: "Observed on July 14 in France and Francophone communities worldwide, Bastille Day commemorates the 1789 Storming of the Bastille and the 1790 Fête de la Fédération — a festival of national unity marked by neighborhood dances (bals populaires), concerts, and fireworks.",
    artwork: { artist: "Claude Monet", title: "Water Lilies (Agapanthus)", date: "c. 1915–26", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "13 19 36",
      panel: "23 32 56",
      accent: "59 130 246",
      onair: "239 68 68",
      border: "46 62 104",
      swatches: ["#0D1324", "#3B82F6", "#EF4444"],
    },
    matchesDate: (d) => matchesFixed(d, 7, [14]),
  },
  {
    id: "obon",
    name: "Obon",
    region: "Japan",
    emoji: "🎐",
    dateLabel: "Aug 13–15",
    shortBlurb: "Lantern-lit summer festival honoring ancestors and uniting neighborhoods in Bon Odori dance.",
    details: "Celebrated in mid-August across Japan, Obon is a heartfelt summer reunion welcoming ancestral spirits home with guiding lanterns (mukaebi). Towns and neighborhoods gather in the warm evening air for Bon Odori folk dances and float glowing paper lanterns down rivers (tōrō nagashi).",
    artwork: { artist: "Utagawa Hiroshige", title: "Eight Views of Kanazawa at Night", date: "1857", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "16 18 34",
      panel: "26 29 52",
      accent: "251 146 60",
      onair: "248 113 113",
      border: "52 56 92",
      swatches: ["#101222", "#FB923C", "#F87171"],
    },
    matchesDate: (d) => matchesFixed(d, 8, [13, 14, 15]),
  },
  {
    id: "enkutatash",
    name: "Enkutatash",
    region: "Ethiopia & East Africa",
    emoji: "🌼",
    dateLabel: "Sep 11 (Sep 12 leap year)",
    shortBlurb: "Ethiopian New Year welcoming sunshine, blooming Adey Abeba daisies, and wishes of peace.",
    details: "Meaning 'Gift of Jewels', Enkutatash arrives in September as the heavy seasonal rains clear and the Ethiopian highlands burst into bright yellow Adey Abeba daisies. Children sing door-to-door offering hand-painted drawings and flowers, while families share traditional coffee ceremonies and feasts.",
    artwork: { artist: "Tigray Master, Empire of Ethiopia", title: "Illuminated Gospel Book Leaf", date: "c. 1440–80", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "24 19 12",
      panel: "38 31 19",
      accent: "250 204 21",
      onair: "34 197 94",
      border: "74 60 36",
      swatches: ["#18130C", "#FACC15", "#22C55E"],
    },
    matchesDate: (d) => {
      const targetDay = isLeapYear(d.getFullYear() + 1) ? 12 : 11;
      return matchesFixed(d, 9, [targetDay]);
    },
  },
  {
    id: "mid_autumn",
    name: "Mid-Autumn / Chuseok",
    region: "China, Korea, Vietnam & Japan",
    emoji: "🥮",
    dateLabel: "8th Lunar Full Moon (Sep–Oct)",
    shortBlurb: "Harvest Moon festival bringing families together over mooncakes, lanterns, and gratitude.",
    details: "Celebrated under the brightest full moon of autumn across China (Zhongqiu Jie), Korea (Chuseok), Vietnam (Tết Trung Thu), and Japan (Tsukimi), this harvest festival gathers generations to share mooncakes or songpyeon, admire the moon, and carry glowing lanterns.",
    artwork: { artist: "Edo Period Master, Japan", title: "Autumn Evening with Full Moon on Musashino Plain", date: "early 1600s", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "12 18 34",
      panel: "22 30 54",
      accent: "253 224 71",
      onair: "251 146 60",
      border: "44 58 96",
      swatches: ["#0C1222", "#FDE047", "#FB923C"],
    },
    matchesDate: (d) => matchesYearMap(d, MID_AUTUMN_DATES),
  },
  {
    id: "kukur_tihar",
    name: "Kukur Tihar",
    region: "Nepal & Himalayan Region",
    emoji: "🐕",
    dateLabel: "Day 2 of Tihar (Oct–Nov)",
    shortBlurb: "Himalayan Day of the Dogs — honoring loyal canine companions with marigold garlands and tika.",
    details: "Celebrated on the second day of Tihar across Nepal and neighboring Himalayan communities, Kukur Tihar dedicates an entire day to honoring dogs — both pets and street dogs alike — for their loyalty and friendship, adorning them with marigold garlands (malla), red vermilion tika, and generous treats.",
    artwork: { artist: "Nepalese Master", title: "Thangka with Amitayus", date: "17th century", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "27 19 11",
      panel: "42 30 18",
      accent: "251 146 60",
      onair: "244 63 94",
      border: "82 54 32",
      swatches: ["#1B130B", "#FB923C", "#F43F5E"],
    },
    matchesDate: (d) => matchesYearMap(d, KUKUR_TIHAR_DATES),
  },
  {
    id: "diwali",
    name: "Diwali",
    region: "India & South Asia",
    emoji: "🪔",
    dateLabel: "Kartik New Moon (Oct–Nov)",
    shortBlurb: "Festival of Lights celebrating the triumph of light over darkness, knowledge, and togetherness.",
    details: "One of South Asia's most beloved festivals, Diwali illuminates homes and streets with rows of clay oil lamps (diyas) and colorful rangoli artwork. Families exchange sweets, open their doors to neighbors, and celebrate wisdom, renewal, and the victory of light over darkness.",
    artwork: { artist: "Lucknow School, Northern India", title: "Royal Women Celebrating Diwali", date: "c. 1760", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "22 13 30",
      panel: "36 22 48",
      accent: "245 158 11",
      onair: "236 72 153",
      border: "72 42 94",
      swatches: ["#160D1E", "#F59E0B", "#EC4899"],
    },
    matchesDate: (d) => matchesYearMap(d, DIWALI_DATES),
  },
  {
    id: "dia_de_los_muertos",
    name: "Día de los Muertos",
    region: "Mexico & Latin America",
    emoji: "🌼",
    dateLabel: "Nov 1–2",
    shortBlurb: "Joyful remembrance of departed loved ones with marigolds, candles, music, and vibrant ofrendas.",
    details: "Observed on November 1 and 2 across Mexico and Latin America, Día de los Muertos honors departed family and friends not with grief, but with warmth, humor, and color. Families build candlelit altars (ofrendas) decorated with orange cempasúchil marigolds, photographs, and favorite foods to welcome their memories.",
    artwork: { artist: "José Guadalupe Posada", title: "The Skeleton of the Buses (Calavera)", date: "c. 1900–10", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "19 11 28",
      panel: "33 20 48",
      accent: "249 115 22",
      onair: "217 70 239",
      border: "68 40 96",
      swatches: ["#130B1C", "#F97316", "#D946EF"],
    },
    matchesDate: (d) => matchesFixed(d, 11, [1, 2]),
  },
  {
    id: "thanksgiving",
    name: "Thanksgiving",
    region: "North America",
    emoji: "🍂",
    dateLabel: "4th Thursday of November",
    shortBlurb: "Autumn harvest gathering centered on gratitude, hospitality, and sharing a table together.",
    details: "Celebrated on the fourth Thursday of November in the United States (and October in Canada), Thanksgiving brings families, friends, and neighbors around a shared autumn harvest table to pause, give thanks, and practice hospitality and generosity.",
    artwork: { artist: "George Inness", title: "Sunny Autumn Day", date: "1892", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "24 17 11",
      panel: "39 28 19",
      accent: "217 119 6",
      onair: "234 88 12",
      border: "78 54 34",
      swatches: ["#18110B", "#D97706", "#EA580C"],
    },
    matchesDate: (d) => isUsThanksgiving(d),
  },
  {
    id: "hanukkah",
    name: "Hanukkah",
    region: "Global Jewish Tradition",
    emoji: "🕎",
    dateLabel: "25 Kislev (8 Nights, Nov–Dec)",
    shortBlurb: "Festival of Lights — lighting the menorah each evening to bring warmth, resilience, and hope.",
    details: "Spanning eight nights starting on 25 Kislev, Hanukkah commemorates the rededication of the Second Temple in Jerusalem. Each evening, families light one more candle on the hanukkiah (menorah) in windows facing the street, sharing songs, dreidel games, and traditional fried treats like latkes and sufganiyot.",
    artwork: { artist: "Anna Dorothea Therbusch", title: "A Scientist Seated at a Desk by Candlelight", date: "1755", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "10 19 36",
      panel: "18 32 58",
      accent: "96 165 250",
      onair: "250 204 21",
      border: "36 62 108",
      swatches: ["#0A1324", "#60A5FA", "#FACC15"],
    },
    matchesDate: (d) => {
      const y = d.getFullYear();
      const curr = HANUKKAH_RANGES[y];
      const prev = HANUKKAH_RANGES[y - 1];
      return (
        (curr ? inDateRange(d, curr[0], curr[1]) : false) ||
        (prev ? inDateRange(d, prev[0], prev[1]) : false)
      );
    },
  },
  {
    id: "christmas",
    name: "Christmas",
    region: "Global",
    emoji: "🎄",
    dateLabel: "Dec 24–25",
    shortBlurb: "Midwinter celebration of warmth, generosity, peace, and gathering with family and friends.",
    details: "Celebrated across the globe on December 24 and 25, Christmas blends centuries of winter traditions centered on generosity, kindness, candlelight, music, and gathering around a warm table with family, friends, and neighbors during the darkest days of the northern winter.",
    artwork: { artist: "Leon Kroll", title: "The Park—Winter", date: "1923", museum: "Cleveland Museum of Art (CC0)" },
    palette: {
      background: "11 23 18",
      panel: "20 38 30",
      accent: "34 197 94",
      onair: "239 68 68",
      border: "38 72 56",
      swatches: ["#0B1712", "#22C55E", "#EF4444"],
    },
    matchesDate: (d) => matchesFixed(d, 12, [24, 25]),
  },
];

export const PSYCHEDELIC_60S_THEME: SeasonalTheme = {
  id: "psychedelic_60s",
  name: "1960s Psychedelic Abstract",
  region: "Surprise Broadcast Theme",
  emoji: "🌀",
  dateLabel: "Random Non-Seasonal Day",
  shortBlurb: "Hand-drawn late-1960s psychedelic ink & gouache swirls, op-art ribbons, and cosmic colour bursts.",
  details: "An occasional surprise visual mode that appears at random on non-seasonal days, celebrating late-1960s hand-drawn psychedelic poster art, liquid light shows, and avant-garde television graphic design.",
  artwork: { artist: "Szklana Skryznka Studio", title: "1960s Hand-Drawn Psychedelic Abstract", date: "2026", museum: "Original Surprise Theme" },
  palette: {
    background: "16 10 28",    // deep midnight indigo-violet
    panel: "28 18 46",
    accent: "236 72 153",      // electric 60s magenta
    onair: "250 204 21",       // marigold gold
    border: "76 42 110",
    swatches: ["#100A1C", "#EC4899", "#22D3EE"],
  },
  matchesDate: () => false,
};

// Rolled once per app launch so a lucky 1-in-500 launch stays active for the whole session without flickering
let sessionPsychedelicRoll: boolean | null = null;

/** True random 1-in-500 per-launch Easter-egg roll (only evaluated on non-seasonal days). */
function shouldTriggerRandomPsychedelicLaunch(): boolean {
  if (sessionPsychedelicRoll === null) {
    sessionPsychedelicRoll = Math.random() < 1 / 500;
  }
  return sessionPsychedelicRoll;
}

// Session cache for random tie-breaking so overlapping days don't flicker on re-render
let cachedRandomKey: string | null = null;
let cachedRandomThemeId: string | null = null;

/**
 * Resolves the active seasonal theme for the given mode:
 * - "off": returns null (hides all seasonal themes, uses default Studio theme)
 * - "auto": checks today's date; if multiple celebrations overlap, picks one randomly;
 *           on ~10% of non-seasonal days, pops up the 1960s Psychedelic Abstract surprise theme
 * - "<theme.id>": forces that specific theme (preview/pin, including "psychedelic_60s")
 */
export function resolveActiveSeasonalTheme(
  mode: string | null | undefined,
  date: Date = new Date()
): { theme: SeasonalTheme | null; matchingToday: SeasonalTheme[] } {
  const matchingToday = SEASONAL_THEMES.filter((t) => t.matchesDate(date));
  const normalized = (mode || "auto").trim();

  if (normalized === "off") {
    return { theme: null, matchingToday };
  }

  if (normalized !== "auto") {
    if (normalized === PSYCHEDELIC_60S_THEME.id) {
      return { theme: PSYCHEDELIC_60S_THEME, matchingToday };
    }
    const pinned = SEASONAL_THEMES.find((t) => t.id === normalized) || null;
    return { theme: pinned, matchingToday };
  }

  if (matchingToday.length === 0) {
    if (shouldTriggerRandomPsychedelicLaunch()) {
      return { theme: PSYCHEDELIC_60S_THEME, matchingToday };
    }
    return { theme: null, matchingToday };
  }
  if (matchingToday.length === 1) {
    return { theme: matchingToday[0], matchingToday };
  }

  // Multiple celebrations overlap today — choose randomly once per session/day
  const key = `${toYmd(date)}:${matchingToday.map((t) => t.id).join(",")}`;
  if (cachedRandomKey !== key || !cachedRandomThemeId) {
    const chosen = matchingToday[Math.floor(Math.random() * matchingToday.length)];
    cachedRandomKey = key;
    cachedRandomThemeId = chosen.id;
  }
  const picked = matchingToday.find((t) => t.id === cachedRandomThemeId) || matchingToday[0];
  return { theme: picked, matchingToday };
}

/**
 * Returns the celebration's themed PNG icon path when a seasonal celebration
 * theme is active, or the original `/app-icon.png` otherwise.
 */
export function getSeasonalIconUrl(themeId: string | null | undefined): string {
  if (!themeId || themeId === PSYCHEDELIC_60S_THEME.id) return "/app-icon.png";
  return `/icons/themes/${themeId}.png`;
}

let lastSyncedNativeIconId: string | null | undefined = undefined;

async function syncNativeAppThemeIcon(themeId: string | null): Promise<void> {
  if (lastSyncedNativeIconId === themeId) return;
  lastSyncedNativeIconId = themeId;

  try {
    if (!themeId || themeId === PSYCHEDELIC_60S_THEME.id) {
      await invoke("set_app_theme_icon", { pngBytes: null });
      return;
    }
    const res = await fetch(getSeasonalIconUrl(themeId));
    if (!res.ok) {
      await invoke("set_app_theme_icon", { pngBytes: null });
      return;
    }
    const buf = await res.arrayBuffer();
    await invoke("set_app_theme_icon", { pngBytes: Array.from(new Uint8Array(buf)) });
  } catch {
    // Non-Tauri browser preview (e.g. LAN player) — ignore safely
  }
}

/**
 * Applies the seasonal palette CSS variables to :root (or resets to default Studio palette when null),
 * and synchronizes the favicon, system tray icon, and Alt-Tab / Dock icon exclusively during the
 * active celebration.
 */
export function applySeasonalTheme(theme: SeasonalTheme | null): void {
  const p = theme ? theme.palette : DEFAULT_STUDIO_PALETTE;
  const root = document.documentElement;
  root.style.setProperty("--color-background", p.background);
  root.style.setProperty("--color-panel", p.panel);
  root.style.setProperty("--color-accent", p.accent);
  root.style.setProperty("--color-onair", p.onair);
  root.style.setProperty("--color-border", p.border);
  if (theme) {
    root.dataset.seasonalTheme = theme.id;
  } else {
    delete root.dataset.seasonalTheme;
  }

  // Update browser/window favicon
  const favicon = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (favicon) {
    favicon.type = "image/png";
    favicon.href = getSeasonalIconUrl(theme?.id ?? null);
  }

  // Sync native OS Tray, Window/Alt-Tab, and macOS Dock/Cmd+Tab icons
  void syncNativeAppThemeIcon(theme?.id ?? null);

  window.dispatchEvent(new CustomEvent("seasonal-theme-changed", { detail: theme }));
}
