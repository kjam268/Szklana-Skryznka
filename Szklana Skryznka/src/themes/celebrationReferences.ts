export interface CelebrationSource {
  label: string;
  url: string;
}

export interface CelebrationReference {
  extendedDetails: string;
  movies: string[];
  series: string[];
  books: string[];
  sources: CelebrationSource[];
}

export const CELEBRATION_REFERENCES: Record<string, CelebrationReference> = {
  chinese_new_year: {
    extendedDetails:
      "Observed at the first new moon of the traditional lunisolar calendar, Lunar New Year (Chūnjié / Spring Festival) spans 15 days from New Year's Eve through the Lantern Festival. Households clean away the old year's dust, hang red couplets and silk lanterns, and gather for the Nian Ye Fan reunion dinner — often the largest annual human migration on Earth. Elders gift red envelopes (hóngbāo) symbolizing protection and good fortune, while lion and dragon dances fill streets with rhythm and shared optimism.",
    movies: [
      "Eat Drink Man Woman (Ang Lee, 1994)",
      "The Farewell (Lulu Wang, 2019)",
      "Over the Moon (Glen Keane, 2020)",
    ],
    series: [
      "Flavorful Origins (Netflix Documentary)",
      "A Bite of China — Spring Festival Episodes",
    ],
    books: [
      "The Joy Luck Club — Amy Tan",
      "A Dictionary of Chinese Symbols — Wolfram Eberhard",
    ],
    sources: [
      { label: "UNESCO — Spring Festival (Intangible Cultural Heritage)", url: "https://ich.unesco.org/en/RL/spring-festival-social-practices-of-the-chinese-people-in-celebration-of-traditional-new-year-02126" },
      { label: "Britannica — Lunar New Year", url: "https://www.britannica.com/topic/Lunar-New-Year" },
    ],
  },
  holi: {
    extendedDetails:
      "Falling on the full moon of the Hindu month of Phalguna, Holi heralds the arrival of spring and celebrates renewal, forgiveness, and the triumph of devotion over arrogance. On the eve of Holika Dahan, communities light bonfires symbolizing the burning away of negativity; the next morning (Rangwali Holi), neighborhoods erupt in music, sweet gujiya pastries, thandai, and clouds of vivid gulal powder. For a day, age and social rank dissolve in shared laughter and color.",
    movies: [
      "Yeh Jawaani Hai Deewani (Ayan Mukerji, 2013)",
      "Goliyon Ki Raasleela Ram-Leela (Sanjay Leela Bhansali, 2013)",
      "Sholay (Ramesh Sippy, 1975)",
    ],
    series: [
      "Raja, Rasoi Aur Anya Kahaniyaan (Epic TV / Netflix)",
      "The Story of India — Michael Wood (BBC)",
    ],
    books: [
      "Festival of Colors — Kabir & Surishtha Sehgal",
      "The Hindus: An Alternative History — Wendy Doniger",
    ],
    sources: [
      { label: "Britannica — Holi Festival", url: "https://www.britannica.com/topic/Holi" },
      { label: "Wikipedia — Holi", url: "https://en.wikipedia.org/wiki/Holi" },
    ],
  },
  eid_al_fitr: {
    extendedDetails:
      "Marking the sighting of the new crescent moon of Shawwal after the month-long fast of Ramadan, Eid al-Fitr ('Festival of Breaking the Fast') centers on gratitude, mercy, and social solidarity. Before communal morning prayers, families give Zakat al-Fitr — charitable food or funds so every member of the community can celebrate with dignity. Homes open to relatives and neighbors for sweet pastries (ma'amoul, sheer khurma, baklava), new clothes, gifts for children, and wishes of peace ('Eid Mubarak').",
    movies: [
      "The Message (Moustapha Akkad, 1976)",
      "A Separation (Asghar Farhadi, 2011)",
      "Caramel (Nadine Labaki, 2007)",
    ],
    series: [
      "Ramy (Hulu)",
      "Ms. Marvel — Episode 3 & Eid Scenes (Disney+)",
    ],
    books: [
      "No god but God — Reza Aslan",
      "The Ramadan Drummer & Eid Tales — Traditional Anthologies",
    ],
    sources: [
      { label: "Britannica — Eid al-Fitr", url: "https://www.britannica.com/topic/Eid-al-Fitr" },
      { label: "Wikipedia — Eid al-Fitr", url: "https://en.wikipedia.org/wiki/Eid_al-Fitr" },
    ],
  },
  nowruz: {
    extendedDetails:
      "Meaning 'New Day', Nowruz has been celebrated for over 3,000 years across Iran, Afghanistan, Central Asia, the Caucasus, and the Balkans at the exact astronomical instant of the vernal equinox. Families spring-clean their homes (khāneh-tekāni), leap over bonfires on Chaharshanbe Suri, and arrange the symbolic Haft-Sin table — seven items beginning with 'S' including sprouting wheatgrass (sabzeh) for rebirth, apples (sib) for beauty, and hyacinths (sonbol) for spring — before spending thirteen days visiting elders and picnicking in nature.",
    movies: [
      "The White Balloon (Jafar Panahi, 1995)",
      "Children of Heaven (Majid Majidi, 1997)",
      "Persepolis (Marjane Satrapi & Vincent Paronnaud, 2007)",
    ],
    series: [
      "Anthony Bourdain: Parts Unknown — Iran",
      "The Art of Persia (BBC Four)",
    ],
    books: [
      "Shahnameh: The Persian Book of Kings — Abolqasem Ferdowsi",
      "Funny in Farsi — Firoozeh Dumas",
    ],
    sources: [
      { label: "UNESCO — Nawrouz / Nowruz (Intangible Cultural Heritage)", url: "https://ich.unesco.org/en/RL/nawrouz-novruz-nowrouz-nowrouz-nawrouz-nauryz-nooruz-nowruz-navruz-nevruz-nowruz-navruz-01161" },
      { label: "UN — International Day of Nowruz", url: "https://www.un.org/en/observances/international-nowruz-day" },
    ],
  },
  hanami: {
    extendedDetails:
      "Literally 'flower viewing', Hanami is Japan's centuries-old spring ritual of gathering beneath blooming sakura (cherry blossom) trees in parks, temple grounds, and riverbanks. Dating back to the Nara and Heian periods, families, friends, and coworkers spread picnic mats to share bento, tea, and song beneath both sunlit petals and lantern-lit evening blossoms (yozakura). Because the full bloom lasts barely a week, Hanami embodies mono no aware — a tender appreciation for life's impermanence and the joy of being together now.",
    movies: [
      "5 Centimeters per Second (Makoto Shinkai, 2007)",
      "Our Little Sister / Umimachi Diary (Hirokazu Kore-eda, 2015)",
      "Sweet Bean / An (Naomi Kawase, 2015)",
    ],
    series: [
      "March Comes in Like a Lion (3-gatsu no Lion)",
      "Midnight Diner: Tokyo Stories (Netflix)",
    ],
    books: [
      "The Tale of Genji — Murasaki Shikibu",
      "Essays in Idleness (Tsurezuregusa) — Yoshida Kenkō",
    ],
    sources: [
      { label: "Britannica — Hanami", url: "https://www.britannica.com/topic/hanami" },
      { label: "Cleveland Museum of Art — Utagawa Hiroshige Collection (CC0)", url: "https://www.clevelandart.org/art/collection/search?search=Hiroshige+cherry+blossom" },
    ],
  },
  songkran: {
    extendedDetails:
      "Celebrated from April 13 to 15 across Thailand, Laos (Pi Mai), Cambodia (Chaul Chnam Thmey), and Myanmar (Thingyan), Songkran marks the traditional solar New Year as the sun enters Aries. Though famous worldwide for joyful community water celebrations in the April heat, its heart is deeply respectful: families visit temples, build ceremonial sand pagodas, and gently pour jasmine-scented water over Buddha statues and the hands of elders (Rot Nam Dam Hua) to ask for blessings and wash away the past year's burdens.",
    movies: [
      "Uncle Boonmee Who Can Recall His Past Lives (Apichatpong Weerasethakul, 2010)",
      "Bangkok Traffic (Love) Story (Adisorn Tresirikasem, 2009)",
      "How to Make Millions Before Grandma Dies (Pat Boonnitipat, 2024)",
    ],
    series: [
      "Street Food: Asia — Bangkok Episode (Netflix)",
      "Somebody Feed Phil — Bangkok",
    ],
    books: [
      "Four Reigns (Si Phaendin) — Kukrit Pramoj",
      "A History of Thailand — Chris Baker & Pasuk Phongpaichit",
    ],
    sources: [
      { label: "UNESCO — Songkran in Thailand (Intangible Cultural Heritage)", url: "https://ich.unesco.org/en/RL/songkran-in-thailand-traditional-thai-new-year-festival-01719" },
      { label: "Britannica — Songkran", url: "https://www.britannica.com/topic/Songkran" },
    ],
  },
  vesak_poya: {
    extendedDetails:
      "Observed on the full moon of May in Sri Lanka and across South and Southeast Asia, Vesak Poya commemorates the birth, enlightenment, and passing (Parinirvana) of Siddhartha Gautama, the Buddha. Cities and villages transform into luminous galleries of handmade octagonal paper lanterns (Vesak koodu) and illuminated storytelling pandals (thorana). Above all, Vesak is a festival of radical generosity: volunteers set up roadside dansal stalls offering free meals, tea, and sweets to every passerby regardless of background.",
    movies: [
      "Little Buddha (Bernardo Bertolucci, 1993)",
      "Spring, Summer, Fall, Winter... and Spring (Kim Ki-duk, 2003)",
      "Samsara (Pan Nalin, 2001)",
    ],
    series: [
      "The Buddha (PBS Documentary, David Grubin)",
      "Seven Wonders of the Buddhist World (BBC)",
    ],
    books: [
      "Siddhartha — Hermann Hesse",
      "Old Path White Clouds — Thich Nhat Hanh",
    ],
    sources: [
      { label: "UN — International Day of Vesak", url: "https://www.un.org/en/observances/vesak-day" },
      { label: "Britannica — Vesak", url: "https://www.britannica.com/topic/Vesak" },
    ],
  },
  noc_kupaly: {
    extendedDetails:
      "Celebrated on the shortest night of the year (June 21–24) across Poland (Noc Kupały / Sobótka), Slavic lands, and the Nordics (Midsommar / Juhannus), this ancient summer solstice festival honors fire, water, sunlight, and community bond. Young and old gather by rivers and lakes to weave wildflower crowns (wianki) fitted with lit candles and float them downstream, sing folk songs around leaping bonfires, and venture into twilight woods in playful search of the mythical blooming fern flower (kwiat paproci).",
    movies: [
      "Cold War / Zimna wojna (Paweł Pawlikowski, 2018)",
      "The Peasants / Chłopi (DK & Hugh Welchman, 2023)",
      "The Night of St. John — Traditional Slavic Folk Cinema",
    ],
    series: [
      "1670 (Netflix Poland — Satirical Period Comedy)",
      "The Witcher (Slavic Folklore Inspirations)",
    ],
    books: [
      "The Peasants (Chłopi) — Władysław Reymont (Nobel Prize)",
      "Slavic Mythology — Aleksander Gieysztor",
    ],
    sources: [
      { label: "Wikipedia — Kupala Night (Noc Kupały)", url: "https://en.wikipedia.org/wiki/Kupala_Night" },
      { label: "Culture.pl — Noc Kupały Traditions", url: "https://culture.pl/en/article/noc-kupaly-the-slavic-festival-of-love" },
    ],
  },
  inti_raymi: {
    extendedDetails:
      "Held every June 24 in Cusco and across the Andean highlands at the Southern Hemisphere winter solstice, Inti Raymi ('Festival of the Sun') was the grandest ceremony of the Inca Empire (Tawantinsuyu). Today it brings together indigenous Quechua communities, musicians, dancers, and visitors at Qorikancha and Sacsayhuamán to express gratitude to Inti (the Sun) and Pachamama (Mother Earth) for the harvest and to welcome the gradual return of longer, warmer days.",
    movies: [
      "The Motorcycle Diaries (Walter Salles, 2004)",
      "Song Without a Name / Canción sin nombre (Melina León, 2019)",
      "The Emperor's New Groove (Mark Dindal, 2000 — playful Andean nod)",
    ],
    series: [
      "Lost Cities with Albert Lin — Machu Picchu & Inca Empire (NatGeo)",
      "The Inca: Masters of the Clouds (BBC Four)",
    ],
    books: [
      "Royal Commentaries of the Incas — Inca Garcilaso de la Vega",
      "The Last Days of the Incas — Kim MacQuarrie",
    ],
    sources: [
      { label: "Britannica — Inti Raymi", url: "https://www.britannica.com/topic/Inti-Raymi" },
      { label: "Wikipedia — Inti Raymi", url: "https://en.wikipedia.org/wiki/Inti_Raymi" },
    ],
  },
  matariki: {
    extendedDetails:
      "Signaled by the midwinter pre-dawn rising of the Matariki (Pleiades) star cluster in Aotearoa / New Zealand, Matariki is the Māori New Year and a national celebration of reflection and unity. Guided by three core principles — Matariki hunga nui (remembrance of those who have passed), Matariki ahunga nui (celebrating the present with shared kai feasts and music), and Matariki manako nui (planning and hoping together for the year ahead) — whānau and communities gather beneath the winter stars.",
    movies: [
      "Whale Rider (Niki Caro, 2002)",
      "Boy (Taika Waititi, 2010)",
      "Cousins (Ainsley Gardiner & Briar Grace-Smith, 2021)",
    ],
    series: [
      "The New Zealand Wars (Documentary)",
      "Origins (Māori Television / Whakaata Māori)",
    ],
    books: [
      "Matariki: The Star of the Year — Rangi Mātāmua",
      "The Bone People — Keri Hulme",
    ],
    sources: [
      { label: "Te Papa Museum — Matariki Māori New Year", url: "https://www.tepapa.govt.nz/discover-collections/read-watch-play/maori/matariki-maori-new-year" },
      { label: "New Zealand Government — Matariki", url: "https://www.matariki.com/" },
    ],
  },
  bastille_day: {
    extendedDetails:
      "Observed every July 14 across France and Francophone communities worldwide, Bastille Day (La Fête Nationale) commemorates both the July 14, 1789 Storming of the Bastille and the 1790 Fête de la Fédération — a landmark celebration of civic unity, liberty, equality, and fraternity. From the night before, neighborhood firehouses host joyful open-air dances (Bals des Pompiers), town squares fill with music and shared banquets, and fireworks illuminate riverbanks from the Eiffel Tower to small villages.",
    movies: [
      "Three Colours: Blue / White / Red (Krzysztof Kieślowski, 1993–94)",
      "Danton (Andrzej Wajda, 1983)",
      "Amélie / Le Fabuleux Destin d'Amélie Poulain (Jean-Pierre Jeunet, 2001)",
    ],
    series: [
      "La Révolution (Netflix — Historical Fantasy)",
      "Paris Police 1900 (Canal+)",
    ],
    books: [
      "Les Misérables — Victor Hugo",
      "Citizens: A Chronicle of the French Revolution — Simon Schama",
    ],
    sources: [
      { label: "Britannica — Bastille Day", url: "https://www.britannica.com/topic/Bastille-Day" },
      { label: "Cleveland Museum of Art — Claude Monet Collection (CC0)", url: "https://www.clevelandart.org/art/1960.81" },
    ],
  },
  obon: {
    extendedDetails:
      "Held in mid-August across Japan, Obon is a deeply moving summer reunion honoring the spirits of departed ancestors. Families return to their ancestral hometowns, light welcoming fires (mukaebi) and paper chōchin lanterns to guide spirits home, and tend family graves. In the warm evenings, whole neighborhoods gather around wooden yagura towers for communal Bon Odori folk dances, culminating in Tōrō Nagashi — floating glowing paper lanterns gently down rivers toward the sea.",
    movies: [
      "Spirited Away (Hayao Miyazaki, 2001)",
      "Tokyo Story (Yasujirō Ozu, 1953)",
      "A Letter to Momo (Hiroyuki Okiura, 2011)",
    ],
    series: [
      "Mushishi (Hiroshi Nagahama)",
      "Natsume's Book of Friends (Natsume Yūjinchō)",
    ],
    books: [
      "Kwaidan: Stories and Studies of Strange Things — Lafcadio Hearn",
      "Before the Coffee Gets Cold — Toshikazu Kawaguchi",
    ],
    sources: [
      { label: "Britannica — Obon Festival", url: "https://www.britannica.com/topic/Bon-festival" },
      { label: "Wikipedia — Obon", url: "https://en.wikipedia.org/wiki/Obon" },
    ],
  },
  enkutatash: {
    extendedDetails:
      "Meaning 'Gift of Jewels', Enkutatash falls on September 11 (September 12 before a leap year) as the heavy summer rains recede and the Ethiopian highlands burst into carpets of bright yellow Adey Abeba daisies. On New Year's Eve, communities light chibo torches and sing; the next morning, children in woven cotton tibeb garments visit neighbors singing traditional songs and offering hand-drawn bouquets, while families gather for aromatic coffee ceremonies (buna) and shared injera feasts.",
    movies: [
      "Lamb (Yared Zeleke, 2015)",
      "Difret (Zeresenay Berhane Mehari, 2014)",
      "Teza (Haile Gerima, 2008)",
    ],
    series: [
      "Africa's Great Civilizations — Henry Louis Gates Jr. (PBS)",
      "Anthony Bourdain: Parts Unknown — Ethiopia",
    ],
    books: [
      "Cutting for Stone — Abraham Verghese",
      "The Shadow King — Maaza Mengiste",
    ],
    sources: [
      { label: "Britannica — Enkutatash", url: "https://www.britannica.com/topic/Enkutatash" },
      { label: "Wikipedia — Enkutatash", url: "https://en.wikipedia.org/wiki/Enkutatash" },
    ],
  },
  mid_autumn: {
    extendedDetails:
      "Celebrated on the 15th day of the 8th lunar month beneath the brightest full moon of autumn, the Mid-Autumn Festival unites East and Southeast Asia — from China's Zhōngqiū Jié to Korea's Chuseok, Vietnam's Tết Trung Thu, and Japan's Tsukimi. Generations gather to give thanks for the harvest, share round mooncakes or half-moon songpyeon symbolizing family wholeness, tell the legend of Chang'e and the Jade Rabbit, and stroll through evening parks carrying glowing paper lanterns.",
    movies: [
      "In the Mood for Love (Wong Kar-wai, 2000)",
      "The Tale of the Princess Kaguya (Isao Takahata, 2013)",
      "Minari (Lee Isaac Chung, 2020)",
    ],
    series: [
      "Reply 1988 (tvN — Korean Family & Chuseok Traditions)",
      "Chef's Table: Asia",
    ],
    books: [
      "The Moon Lady — Amy Tan",
      "Pachinko — Min Jin Lee",
    ],
    sources: [
      { label: "Britannica — Mid-Autumn Festival", url: "https://www.britannica.com/topic/Mid-Autumn-Festival" },
      { label: "Wikipedia — Chuseok", url: "https://en.wikipedia.org/wiki/Chuseok" },
    ],
  },
  kukur_tihar: {
    extendedDetails:
      "Celebrated on the second day of Nepal's five-day Tihar (Deepawali) festival and across neighboring Himalayan communities, Kukur Tihar ('Day of the Dogs') is one of the world's most heartwarming celebrations of interspecies gratitude. Dogs — cherished pets, working guard dogs, and neighborhood street dogs alike — are honored as loyal companions and messengers of Yama. People adorn them with fragrant marigold garlands (malla), place a red vermilion tika on their foreheads, and serve them generous festive meals.",
    movies: [
      "Hachi: A Dog's Tale (Lasse Hallström, 2009)",
      "Himalaya / Caravan (Éric Valli, 1999)",
      "Isle of Dogs (Wes Anderson, 2018)",
    ],
    series: [
      "Dogs (Netflix Documentary Series)",
      "Himalaya with Michael Palin (BBC)",
    ],
    books: [
      "The Snow Leopard — Peter Matthiessen",
      "Palpasa Café — Narayan Wagle",
    ],
    sources: [
      { label: "Wikipedia — Kukur Tihar", url: "https://en.wikipedia.org/wiki/Kukur_Tihar" },
      { label: "Britannica — Tihar Festival", url: "https://www.britannica.com/topic/Diwali" },
    ],
  },
  diwali: {
    extendedDetails:
      "Known across the world as the Festival of Lights, Diwali (Deepawali) spans five days culminating on the darkest new-moon night of Kartik. Homes, courtyards, and temples glow with rows of earthen oil lamps (diyas) and intricate colored-sand rangoli art welcoming prosperity, wisdom, and harmony. Celebrated across Hindu, Jain, Sikh (Bandi Chhor Divas), and Newar Buddhist traditions, Diwali brings families and neighbors together to exchange sweets, open doors, and celebrate light prevailing over darkness.",
    movies: [
      "Kabhi Khushi Kabhie Gham (Karan Johar, 2001)",
      "Monsoon Wedding (Mira Nair, 2001)",
      "The Lunchbox (Ritesh Batra, 2013)",
    ],
    series: [
      "Never Have I Ever — Diwali Episodes (Netflix)",
      "Made in Heaven (Prime Video)",
    ],
    books: [
      "The Ramayana — R. K. Narayan (Retelling)",
      "The Palace of Illusions — Chitra Banerjee Divakaruni",
    ],
    sources: [
      { label: "Britannica — Diwali", url: "https://www.britannica.com/topic/Diwali" },
      { label: "Wikipedia — Diwali", url: "https://en.wikipedia.org/wiki/Diwali" },
    ],
  },
  dia_de_los_muertos: {
    extendedDetails:
      "Observed on November 1 and 2 across Mexico and Latin America, Día de los Muertos is a luminous, joyful reunion between the living and the memories of departed loved ones. Blending Indigenous Mesoamerican rituals with Catholic All Saints' and All Souls' Days, families craft multi-tiered altars (ofrendas) draped with vibrant papel picado, glowing candles, photographs, pan de muerto, and trails of bright orange cempasúchil marigolds whose scent guides spirits home for music, storytelling, and affection.",
    movies: [
      "Coco (Lee Unkrich & Adrian Molina, 2017)",
      "The Book of Life (Jorge R. Gutiérrez, 2014)",
      "Macario (Roberto Gavaldón, 1960)",
    ],
    series: [
      "Maya and the Three (Jorge R. Gutiérrez, Netflix)",
      "Taco Chronicles (Netflix)",
    ],
    books: [
      "Pedro Páramo — Juan Rulfo",
      "The Labyrinth of Solitude — Octavio Paz",
    ],
    sources: [
      { label: "UNESCO — Indigenous Festivity Dedicated to the Dead", url: "https://ich.unesco.org/en/RL/indigenous-festivity-dedicated-to-the-dead-00054" },
      { label: "Britannica — Day of the Dead", url: "https://www.britannica.com/topic/Day-of-the-Dead" },
    ],
  },
  thanksgiving: {
    extendedDetails:
      "Celebrated on the fourth Thursday of November in the United States (and the second Monday of October in Canada), Thanksgiving is an autumn harvest holiday centered on gratitude, hospitality, and gathering across distances. Friends, families, and neighbors pause their routines to share a seasonal meal, reflect on what they are thankful for, and volunteer in community kitchens so everyone has a seat at the table.",
    movies: [
      "Planes, Trains and Automobiles (John Hughes, 1987)",
      "Pieces of April (Peter Hedges, 2003)",
      "A Charlie Brown Thanksgiving (Bill Melendez, 1973)",
    ],
    series: [
      "Friends — The Thanksgiving Episodes",
      "The Bear — 'Fishes' & Family Table Episodes (FX)",
    ],
    books: [
      "Braiding Sweetgrass — Robin Wall Kimmerer (Haudenosaunee Thanksgiving Address)",
      "Thanksgiving: The Biography of an American Holiday — James W. Baker",
    ],
    sources: [
      { label: "Britannica — Thanksgiving Day", url: "https://www.britannica.com/topic/Thanksgiving-Day" },
      { label: "Smithsonian NMAI — American Indian Perspectives on Thanksgiving", url: "https://americanindian.si.edu/nk360/informational/rethinking-thanksgiving" },
    ],
  },
  hanukkah: {
    extendedDetails:
      "Beginning on the 25th day of Kislev and lasting eight nights, Hanukkah ('Dedication') commemorates the rededication of the Second Temple in Jerusalem and the miracle of a single day's cruse of oil burning for eight days. Each evening, families kindle one additional candle on the nine-branched hanukkiah placed in a window to share light with the whole street, accompanied by blessings, songs, spinning dreidels, and crispy olive-oil treats like potato latkes and sufganiyot.",
    movies: [
      "Fiddler on the Roof (Norman Jewison, 1971)",
      "An American Tail (Don Bluth, 1986)",
      "The Hebrew Hammer (Jonathan Kesselman, 2003)",
    ],
    series: [
      "Rugrats — 'A Rugrats Chanukah' (Classic Special)",
      "Shtisel (Netflix)",
    ],
    books: [
      "The Power of Light: Eight Stories for Hanukkah — Isaac Bashevis Singer",
      "Hershel and the Hanukkah Goblins — Eric A. Kimmel",
    ],
    sources: [
      { label: "Britannica — Hanukkah", url: "https://www.britannica.com/topic/Hanukkah" },
      { label: "My Jewish Learning — Hanukkah 101", url: "https://www.myjewishlearning.com/article/hanukkah-101/" },
    ],
  },
  christmas: {
    extendedDetails:
      "Observed globally on December 24 and 25, Christmas weaves together religious observance and centuries of winter solstice hospitality across cultures — from Polish Wigilia twelve-dish suppers and Nordic Jul candlelight to Mexican Las Posadas and caroling under evergreen trees. At the darkest point of the northern winter, it invites communities to slow down, share warmth and music, exchange thoughtful gifts, and extend kindness to neighbors and strangers alike.",
    movies: [
      "It's a Wonderful Life (Frank Capra, 1946)",
      "Klaus (Sergio Pablos, 2019)",
      "Fanny and Alexander (Ingmar Bergman, 1982)",
    ],
    series: [
      "Dash & Lily (Netflix)",
      "The Muppet Christmas Carol / Classic Holiday Specials",
    ],
    books: [
      "A Christmas Carol — Charles Dickens",
      "Letters from Father Christmas — J. R. R. Tolkien",
    ],
    sources: [
      { label: "Britannica — Christmas", url: "https://www.britannica.com/topic/Christmas" },
      { label: "Wikipedia — Christmas Traditions Worldwide", url: "https://en.wikipedia.org/wiki/Christmas" },
    ],
  },
};
