# Translation quality check

How the Opus-MT models chosen for live caption translation (Task 5 of the
call-recording plan) were checked, and the results per language pair.

## Method

- Source sentences: `src-tauri/tests/fixtures/translation-en.txt`, 30 original
  English sentences written for this check in the register of spoken Buddhist
  teachings and online meetings (short and long, colloquial, a few names and
  terms). None comes from a real recording.
- Models: Helsinki-NLP Opus-MT models from Hugging Face, converted with
  `scripts/convert-translation-model.py` (float16 weights, loaded as float32;
  on en-fr, 29 of 30 outputs matched the float32 weights' word for word and
  the 30th was an equally correct rewording).
  There is no single-pair `opus-mt-en-pt`; Portuguese uses the multi-target
  `opus-mt-en-ROMANCE` with its `>>pt<<` token, and Chinese the `>>cmn_Hans<<`
  token of `opus-mt-en-zh`.
- Runtime: `engine::translate::Translator` (candle 0.11.1, Marian, greedy, CPU,
  Apple M-series, release build), compiled into a small timing harness outside
  the app. Each sentence was timed after one warm-up call; load time is the
  whole `Translator::load`.
- Tokenizers: the converted tokenizers produce exactly the pieces SentencePiece
  produces from the original `.spm` files on all 30 sentences plus edge cases
  (double spaces, accents, curly quotes, full-width characters) for every pair.
- Gate: median under 300 ms per sentence, and the meaning right on at least
  26 of 30. A sentence passes when a native reader would get the meaning
  without effort, even if the wording is clumsy; it fails on a wrong key term,
  a reversed or lost meaning, or garbled grammar. Judged by the implementer
  (a language model); French, Spanish, German, Italian and Portuguese with good
  confidence, Dutch, Russian and Chinese with less. The owner should confirm the
  French verdicts, and a native reader the Dutch and Russian ones, which sit
  exactly on the threshold.

## Results

| Pair | Model | Load | Median | p90 | Max | Meaning right | Gate |
|------|-------|------|--------|-----|-----|---------------|------|
| en-fr | Helsinki-NLP/opus-mt-en-fr | 140 ms | 179 ms | 252 ms | 273 ms | 29/30 | pass |
| en-es | Helsinki-NLP/opus-mt-en-es | 147 ms | 171 ms | 200 ms | 230 ms | 29/30 | pass |
| en-de | Helsinki-NLP/opus-mt-en-de | 134 ms | 165 ms | 223 ms | 239 ms | 29/30 | pass |
| en-it | Helsinki-NLP/opus-mt-en-it | 164 ms | 201 ms | 253 ms | 321 ms | 28/30 | pass |
| en-pt | Helsinki-NLP/opus-mt-en-ROMANCE with `>>pt<<` | 152 ms | 201 ms | 461 ms | 992 ms | 28/30 | pass |
| en-nl | Helsinki-NLP/opus-mt-en-nl | 155 ms | 192 ms | 215 ms | 292 ms | 26/30 | pass |
| en-ru | Helsinki-NLP/opus-mt-en-ru | 153 ms | 175 ms | 248 ms | 271 ms | 26/30 | pass |
| en-zh | Helsinki-NLP/opus-mt-en-zh with `>>cmn_Hans<<` | 182 ms | 143 ms | 190 ms | 196 ms | 25/30 | **fail** |

The Portuguese maximum (992 ms) was a single outlier in the last run; the
previous run of the same files gave a maximum of 270 ms with identical output.

Metal (candle's `metal` feature, en-fr only): median 69 ms, p90 99 ms, same
output word for word, but about 5 s to load (shader compilation). Not enabled:
the CPU already meets the budget, and during a call the GPU runs the live
Whisper model.

Local-only check: 25 sentences sampled from two of the owner's real English
teaching transcripts (not committed): en-fr 17/25 acceptable, median 274 ms,
p90 406 ms (these sentences are longer, up to 35 words). Most failures were
Vajrayana terms ("empowerment" rendered as "autonomisation"/"pouvoir",
"mudra" as "boue"). en-es and en-de took a median of 265 ms and 240 ms on
the same sample (quality not scored).

Pairs to list in `TRANSLATIONS`: fr, es, de, it, pt, nl, ru. Chinese fails the
gate and is left out.

## Sentences and verdicts

### en-fr (French): 29/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Bonjour à tous et bienvenue. | ok (drops "back") |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | Vous m'entendez tous clairement, ou le son se coupe-t-il encore ? | ok |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Avant de commencer, prenons un moment pour régler l'esprit et simplement remarquer le souffle. | ok ("régler l'esprit" is awkward ("apaiser")) |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Aujourd'hui, je voudrais parler de patience, qui est l'une des six perfections. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Quand la colère surgit, nous ne la repoussons pas; nous la regardons avec curiosité. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Ok, donc je pense que nous pouvons passer au point suivant de l'ordre du jour. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Shantideva dit qu'il n'y a pas de mal comme la colère et aucune pratique comme la patience. | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | Si vous avez une question, levez la main ou écrivez-la dans le chat. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | Le but n'est pas d'arrêter de penser, mais d'arrêter d'être emportés par nos pensées. | ok |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Désolé, je n'ai pas compris, tu pourrais répéter la dernière partie ? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | La compassion est le souhait que tous les êtres soient libres de la souffrance et de ses causes. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | Nous allons faire une courte pause de dix minutes et continuer avec la méditation. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | Parfois, nous avons le sentiment que nous n'avons pas le temps de nous entraîner, mais même cinq minutes par jour fait une différence. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Rinpoche enseignera à Lyon le mois prochain, et l'inscription est déjà ouverte. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Laissez-moi partager mon écran pour que tout le monde puisse voir le calendrier. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | L'impermanence n'est pas quelque chose de triste; c'est ce qui rend possible le changement et la croissance. | ok |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Merci beaucoup d'être ici ce soir, ça compte vraiment beaucoup pour nous. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | Le professeur nous a rappelé que la bonté commence par les gens les plus proches de nous. | ok |
| 19 | Who is going to take the notes for this meeting? | Qui prendra les notes pour cette réunion ? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Reposez votre attention légèrement sur le son de la cloche, et quand elle s'efface, reposez-vous dans le silence. | ok |
| 21 | We still need someone to help with the translation of the prayer booklet. | Nous avons encore besoin de quelqu'un pour aider à la traduction du livret de prière. | ok |
| 22 | Please mute your microphone when you are not speaking. | S'il vous plaît, mutez votre microphone quand vous ne parlez pas. | ok |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | Dans le Sutra Cœur, la forme est le vide et le vide est aussi forme. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Je pense qu'il y a un malentendu, alors laissez-moi vous expliquer différemment. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | La retraite commence le vendredi soir et se termine le dimanche après le déjeuner. | ok |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Quand nous dévouons le mérite, nous partageons avec tout le monde la bonté qui vient de notre pratique. | fail: "dévouons" (devote) instead of "dédions": wrong term for dedicating merit |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Honnêtement, j'étais un peu nerveux au début, mais le groupe m'a fait me sentir chez moi. | ok |
| 28 | Does anyone have anything else to add before we close? | Quelqu'un a-t-il autre chose à ajouter avant de fermer ? | ok ("fermer" is literal for closing a meeting) |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | L'esprit est comme le ciel, et les pensées sont comme des nuages qui passent par lui. | ok ("passent par lui" is clumsy) |
| 30 | May all beings be happy, and may we meet again soon. | Que tous les êtres soient heureux, et que nous nous rencontrions bientôt. | ok |

### en-es (Spanish): 29/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Buenos días a todos, y bienvenidos de nuevo. | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | ¿Me pueden oír claramente o el sonido se está cortando otra vez? | ok |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Antes de empezar, tomemos un momento para calmar la mente y simplemente observemos el aliento. | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Hoy me gustaría hablar de paciencia, que es una de las seis perfecciones. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Cuando surge la ira, no la alejamos; la miramos con curiosidad. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Bien, entonces creo que podemos pasar al siguiente punto de la agenda. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Shantideva dice que no hay mal como la ira y no hay práctica como la paciencia. | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | Si tienes una pregunta, levanta la mano o escríbela en el chat. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | El punto no es dejar de pensar, sino dejar de ser arrastrados por nuestros pensamientos. | ok |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Lo siento, no lo he pillado, ¿podría repetir la última parte? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | La compasión es el deseo de que todos los seres estén libres del sufrimiento y de sus causas. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | Tomaremos un breve descanso de diez minutos y luego continuaremos con la meditación. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | A veces sentimos que no tenemos tiempo para practicar, pero incluso cinco minutos al día marca la diferencia. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Rinpoche enseñará en Lyon el mes que viene, y la inscripción ya está abierta. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Permítanme compartir mi pantalla para que todos puedan ver el horario. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | La impermanencia no es algo triste; es lo que hace posible el cambio y el crecimiento. | ok |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Muchas gracias por estar aquí esta noche, realmente significa mucho para nosotros. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | El maestro nos recordó que la bondad comienza con las personas más cercanas a nosotros. | ok |
| 19 | Who is going to take the notes for this meeting? | ¿Quién va a tomar las notas para esta reunión? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Descanse ligeramente su atención en el sonido de la campana, y cuando se desvanece, descanse en el silencio. | ok (indicative where a subjunctive is expected) |
| 21 | We still need someone to help with the translation of the prayer booklet. | Todavía necesitamos a alguien que nos ayude con la traducción del folleto de oración. | ok |
| 22 | Please mute your microphone when you are not speaking. | Por favor, silencia tu micrófono cuando no estés hablando. | ok |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | En el Sutra del Corazón, la forma es vacío y el vacío también es forma. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Creo que hay un malentendido, así que permítanme explicarlo de una manera diferente. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | El retiro comienza el viernes por la noche y termina el domingo después del almuerzo. | ok |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Cuando dedicamos el mérito, compartimos con todos cualquier cosa que la bondad vino de nuestra práctica. | fail: second half is ungrammatical ("cualquier cosa que la bondad vino de") |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Honestamente, estaba un poco nervioso al principio, pero el grupo me hizo sentir como en casa. | ok |
| 28 | Does anyone have anything else to add before we close? | ¿Alguien tiene algo más que añadir antes de cerrar? | ok |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | La mente es como el cielo, y los pensamientos son como nubes que pasan por él. | ok |
| 30 | May all beings be happy, and may we meet again soon. | Que todos los seres sean felices, y que nos volvamos a encontrar pronto. | ok |

### en-de (German): 29/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Guten Morgen, alle zusammen. Willkommen zurück. | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | Hörst du mich alle klar, oder ist der Ton wieder raus? | ok (grammar ("Hörst du mich alle")) |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Bevor wir beginnen, nehmen wir uns einen Moment Zeit, um den Geist zu beruhigen und einfach den Atem zu bemerken. | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Heute möchte ich über Geduld sprechen, die eine der sechs Perfektionen ist. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Wenn Wut entsteht, schieben wir sie nicht weg; wir schauen sie mit Neugierde an. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Okay, also ich denke, wir können zum nächsten Punkt auf der Tagesordnung kommen. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Shantideva sagt, dass es kein Böses wie Zorn und keine Praxis wie Geduld gibt. | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | Wenn Sie eine Frage haben, heben Sie bitte Ihre Hand oder schreiben Sie sie in den Chat. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | Es geht nicht darum, das Denken zu stoppen, sondern damit aufzuhören, von unseren Gedanken weggetragen zu werden. | ok |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Tut mir leid, das habe ich nicht verstanden, könntest du den letzten Teil wiederholen? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | Mitgefühl ist der Wunsch, dass alle Wesen frei von Leiden und ihren Ursachen sind. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | Wir werden eine kurze Pause von zehn Minuten machen und dann mit der Meditation fortfahren. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | Manchmal haben wir das Gefühl, dass wir keine Zeit zum Üben haben, aber sogar fünf Minuten am Tag macht einen Unterschied. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Rinpoche wird nächsten Monat in Lyon unterrichten, und die Registrierung ist bereits offen. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Ich teile meinen Bildschirm, damit jeder den Zeitplan sehen kann. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | Unbeständigkeit ist nicht etwas Trauriges, sondern das macht Veränderung und Wachstum möglich. | ok |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Vielen Dank, dass Sie heute Abend hier sind, das bedeutet uns wirklich viel. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | Der Lehrer erinnerte uns daran, dass Freundlichkeit mit den Menschen beginnt, die uns am nächsten stehen. | ok |
| 19 | Who is going to take the notes for this meeting? | Wer wird die Notizen für dieses Treffen machen? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Ruhen Sie Ihre Aufmerksamkeit leicht auf den Klang der Glocke, und wenn sie verblasst, ruhen Sie in der Stille. | ok |
| 21 | We still need someone to help with the translation of the prayer booklet. | Wir brauchen noch jemanden, der bei der Übersetzung der Gebetsbroschüre hilft. | ok |
| 22 | Please mute your microphone when you are not speaking. | Bitte stumm dein Mikrofon, wenn du nicht sprichst. | ok ("stumm" used as a verb) |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | Im Sutra des Herzens ist Form Leere und Leere auch Form. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Ich glaube, es gibt ein Missverständnis, also lassen Sie mich es auf eine andere Weise erklären. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | Der Rückzug beginnt am Freitagabend und endet am Sonntag nach dem Mittagessen. | fail: "Rückzug" is a military retreat, not a meditation retreat |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Wenn wir das Verdienst widmen, teilen wir mit jedem, was Güte aus unserer Praxis kam. | ok (slightly broken grammar) |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Ehrlich gesagt war ich anfangs etwas nervös, aber die Gruppe hat mich wie zu Hause fühlen lassen. | ok |
| 28 | Does anyone have anything else to add before we close? | Hat noch jemand etwas hinzuzufügen, bevor wir schließen? | ok |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | Der Geist ist wie der Himmel, und die Gedanken sind wie Wolken, die durch ihn hindurchziehen. | ok |
| 30 | May all beings be happy, and may we meet again soon. | Mögen alle Wesen glücklich sein und mögen wir uns bald wiedersehen. | ok |

### en-it (Italian): 28/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Buongiorno a tutti e bentornati. | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | Potete sentirmi chiaramente o il suono sta di nuovo finendo? | fail: "sta finendo" (is ending) for "cutting out" |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Prima di iniziare, prendiamoci un momento per calmare la mente e semplicemente notare il respiro. | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Oggi vorrei parlare della pazienza, che è una delle sei perfezioni. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Quando sorge la rabbia, non la spingiamo via; la guardiamo con curiosità. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Ok, quindi credo che possiamo passare al prossimo punto all'ordine del giorno. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Shantideva dice che non c'è male come rabbia e nessuna pratica come pazienza. | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | Se hai una domanda, alza la mano o scrivila nella chat. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | Il punto non è smettere di pensare, ma di smettere di essere trascinati via dai nostri pensieri. | ok |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Scusa, non l'ho capito, potresti ripetere l'ultima parte? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | La compassione è il desiderio che tutti gli esseri siano liberi dalla sofferenza e dalle sue cause. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | Faremo una breve pausa di dieci minuti e poi continueremo con la meditazione. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | A volte ci sentiamo di non avere tempo per esercitarci, ma anche cinque minuti al giorno fanno la differenza. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Rinpoche insegnerà a Lione il mese prossimo, e la registrazione è già aperta. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Lasciatemi condividere il mio schermo in modo che tutti possano vedere il programma. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | L'impermanenza non è una cosa triste; è ciò che rende possibile il cambiamento e la crescita. | ok |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Grazie mille per essere qui stasera, significa davvero molto per noi. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | Il maestro ci ha ricordato che la gentilezza inizia con le persone più vicine a noi. | ok |
| 19 | Who is going to take the notes for this meeting? | Chi prendera' gli appunti per questa riunione? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Riposate leggermente l'attenzione sul suono della campana, e quando si sbiadisce, riposate nel silenzio. | ok |
| 21 | We still need someone to help with the translation of the prayer booklet. | Abbiamo ancora bisogno di qualcuno che aiuti con la traduzione del libretto di preghiera. | ok |
| 22 | Please mute your microphone when you are not speaking. | Per favore, muti il microfono quando non parli. | fail: "muti il microfono" means "change the microphone" |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | Nel Sutra del Cuore, la forma è vuoto e anche il vuoto è forma. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Credo che ci sia un malinteso, quindi lasciate che vi spieghi in modo diverso. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | Il ritiro inizia venerdì sera e termina domenica dopo pranzo. | ok |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Quando dedichiamo il merito, condividiamo con tutti qualsiasi bontà provenga dalla nostra pratica. | ok |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Onestamente, ero un po' nervoso all'inizio, ma il gruppo mi ha fatto sentire a casa. | ok |
| 28 | Does anyone have anything else to add before we close? | Qualcuno ha qualcos'altro da aggiungere prima di chiudere? | ok |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | La mente è come il cielo, e i pensieri sono come nuvole che vi passano attraverso. | ok |
| 30 | May all beings be happy, and may we meet again soon. | Che tutti gli esseri siano felici e che ci rincontriamo presto. | ok |

### en-pt (Portuguese): 28/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Bom dia a todos, e bem-vindos de volta. | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | Conseguem ouvir-me claramente, ou o som está a cortar-se outra vez? | ok |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Antes de começarmos, vamos tomar um momento para acalmar a mente e simplesmente notar a respiração. | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Hoje gostaria de falar sobre a paciência, que é uma das seis perfeições. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Quando surge raiva, não a afastamos; olhamos para ela com curiosidade. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Acho que podemos passar ao próximo ponto da agenda. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Shantideva diz que não há mal como a raiva e não há prática como a paciência. | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | Se você tiver uma pergunta, por favor, levante a mão ou escreva-a no chat. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | O ponto não é parar de pensar, mas parar de ser levado pelos nossos pensamentos. | ok |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Desculpa, não percebi, podes repetir a última parte? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | A compaixão é o desejo de que todos os seres estejam livres do sofrimento e das suas causas. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | Vamos fazer uma pausa curta de dez minutos e depois continuar com a meditação. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | Às vezes, achamos que não temos tempo para praticar, mas até mesmo cinco minutos por dia fazem a diferença. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Rinpoche vai ensinar em Lyon no próximo mês, e o registro já está aberto. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Deixe-me partilhar o meu ecrã para que todos possam ver o horário. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | A impermanência não é algo triste; é o que torna possível a mudança e o crescimento. | ok |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Muito obrigado por estares aqui esta noite, significa muito para nós. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | O professor lembrou - nos que a bondade começa com as pessoas mais próximas de nós. | ok ("lembrou - nos": the model emits spaced hyphens) |
| 19 | Who is going to take the notes for this meeting? | Quem vai tomar as notas para esta reunião? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Descanse levemente a sua atenção no som do sino, e quando ele desvanecer, descanse no silêncio. | ok |
| 21 | We still need someone to help with the translation of the prayer booklet. | Ainda precisamos de alguém para ajudar na tradução do folheto de oração. | ok |
| 22 | Please mute your microphone when you are not speaking. | Por favor, mude o microfone quando não estiver a falar. | fail: "mude o microfone" means "change the microphone" |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | No Sutra do Coração, a forma é vazio e o vazio também é forma. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Acho que há um mal-entendido, por isso deixe-me explicar de uma forma diferente. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | O retiro começa na sexta à noite e termina no domingo após o almoço. | ok |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Quando dedicamos o mérito, compartilhamos com todos o que a bondade veio da nossa prática. | fail: second half is ungrammatical ("o que a bondade veio da") |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Sinceramente, no início estava um pouco nervoso, mas o grupo fez-me sentir em casa. | ok |
| 28 | Does anyone have anything else to add before we close? | Alguém tem mais alguma coisa para acrescentar antes de fecharmos? | ok |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | A mente é como o céu, e os pensamentos são como nuvens que passam por ele. | ok |
| 30 | May all beings be happy, and may we meet again soon. | Que todos os seres sejam felizes, e que nos encontremos em breve. | ok |

### en-nl (Dutch): 26/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Goedemorgen, iedereen, en welkom terug. | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | Horen jullie me duidelijk of wordt het geluid weer geluid? | fail: "wordt het geluid weer geluid" is meaningless |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Voordat we beginnen, laten we even de geest kalmeren en gewoon de adem opmerken. | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Vandaag wil ik het hebben over geduld, een van de zes perfecties. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Als er woede ontstaat, duwen we het niet weg; we kijken ernaar met nieuwsgierigheid. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Oké, dus ik denk dat we verder kunnen gaan naar het volgende punt op de agenda. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Shantideva zegt dat er geen kwaad is zoals woede en geen oefening zoals geduld. | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | Als u een vraag heeft, steek dan uw hand op of schrijf het in de chat. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | Het punt is niet te stoppen met denken, maar te stoppen met mee te nemen door onze gedachten. | fail: "te stoppen met mee te nemen door" is garbled |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Sorry, ik heb dat niet gezien, kun je het laatste deel herhalen? | fail: "niet gezien" (didn't see) for "didn't catch" |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | Mededogen is de wens dat alle wezens vrij zijn van lijden en hun oorzaken. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | We nemen een korte pauze van tien minuten en gaan dan verder met de meditatie. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | Soms hebben we het gevoel dat we geen tijd hebben om te oefenen, maar zelfs vijf minuten per dag maakt een verschil. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Rinpoche geeft volgende maand les in Lyon en de registratie is al open. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Ik deel mijn scherm zodat iedereen het schema kan zien. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | Onlust is niet iets triests, het is wat verandering en groei mogelijk maakt. | fail: "Onlust" (displeasure) for "impermanence" |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Bedankt dat je hier bent vanavond, het betekent veel voor ons. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | De leraar herinnerde ons eraan dat vriendelijkheid begint bij de mensen die het dichtst bij ons staan. | ok |
| 19 | Who is going to take the notes for this meeting? | Wie gaat de aantekeningen maken voor deze vergadering? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Rust uw aandacht licht op het geluid van de bel, en wanneer het vervaagt, rust in de stilte. | ok |
| 21 | We still need someone to help with the translation of the prayer booklet. | We hebben nog iemand nodig om te helpen met de vertaling van het gebedsboekje. | ok |
| 22 | Please mute your microphone when you are not speaking. | Alsjeblieft, demp je microfoon als je niet praat. | ok |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | In de Hartsutra is vorm leegte en leegte is ook vorm. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Ik denk dat er een misverstand is, dus laat ik het op een andere manier uitleggen. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | Het retraite begint op vrijdagavond en eindigt op zondag na de lunch. | ok |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Wanneer we de verdienste opdragen, delen we wat goedheid uit onze praktijk met iedereen komt. | ok (clumsy word order) |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Ik was eerst wat nerveus, maar ik voelde me thuis door de groep. | ok |
| 28 | Does anyone have anything else to add before we close? | Heeft iemand nog iets toe te voegen voordat we sluiten? | ok |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | Geest is als de hemel, en gedachten zijn als wolken die er doorheen gaan. | ok |
| 30 | May all beings be happy, and may we meet again soon. | Mogen alle wezens gelukkig zijn, en mogen we elkaar snel weer ontmoeten. | ok |

### en-ru (Russian): 26/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | Доброе утро, все, и добро пожаловать обратно. | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | Вы все слышите меня ясно или звук снова вырубается? | ok |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | Прежде чем мы начнем, давайте возьмем минуту, чтобы успокоить разум и просто заметим дыхание. | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | Сегодня я хотел бы поговорить о терпении, которое является одним из шести совершенств. | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | Когда возникает гнев, мы не отталкиваем его, мы смотрим на него с любопытством. | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | Ладно, думаю, мы можем перейти к следующему пункту повестки дня. | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | Шантидава говорит, что нет зла, как гнев, и нет практики, как терпение. | ok (name misspelled (Шантидава)) |
| 8 | If you have a question, please raise your hand or write it in the chat. | Если у вас есть вопрос, поднимите руку или напишите в разговоре. | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | Дело не в том, чтобы перестать думать, а в том, чтобы перестать быть увлеченными нашими мыслями. | ok |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | Простите, я не понял, не могли бы вы повторить последнюю часть? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | Сострадание - это желание, чтобы все люди были свободны от страданий и причин. | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | Мы сделаем короткий перерыв в десять минут, а затем продолжим медитацию. | ok |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | Иногда мы чувствуем, что у нас нет времени на тренировки, но даже пять минут в день это имеет значение. | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | Ринпоче будет преподавать в Лионе в следующем месяце, и регистрация уже открыта. | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | Позвольте мне поделиться своим экраном, чтобы все могли увидеть расписание. | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | Нестабильность не является чем-то печальным; именно это делает возможными перемены и рост. | fail: "Нестабильность" (instability) for "impermanence" |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | Спасибо, что пришли сегодня, это очень много значит для нас. | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | Учитель напомнил нам, что доброта начинается с самых близких нам людей. | ok |
| 19 | Who is going to take the notes for this meeting? | Кто будет принимать записи на эту встречу? | fail: "принимать записи" (receive records) for "take the notes" |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | Отдыхайте спокойно от звука колокольчика, а когда он исчезнет, успокойтесь в тишине. | fail: "rest calmly from the sound of the bell": meaning lost |
| 21 | We still need someone to help with the translation of the prayer booklet. | Нам все еще нужен кто - то, кто поможет перевести брошюру о молитве. | ok |
| 22 | Please mute your microphone when you are not speaking. | Пожалуйста, выключите микрофон, когда вы не говорите. | ok |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | В « Сердце сутра » форма — пустота, а пустота — тоже форма. | ok |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | Я думаю, что это недоразумение, так что позвольте мне объяснить это другим образом. | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | Отъезд начинается в пятницу вечером и заканчивается в воскресенье после обеда. | fail: "Отъезд" (departure) for "retreat" |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | Когда мы посвящаем свои достоинства, мы делимся со всеми добром, что мы делаем. | ok (loose but acceptable) |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | Честно говоря, сначала я немного нервничал, но группа заставила меня чувствовать себя как дома. | ok |
| 28 | Does anyone have anything else to add before we close? | Кто-нибудь еще что-нибудь хочет добавить до закрытия? | ok |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | Разум как небо, а мысли - как облака, проходящие через него. | ok |
| 30 | May all beings be happy, and may we meet again soon. | Пусть все существа будут счастливы, и давайте встретимся снова. | ok |

### en-zh (Chinese (Simplified)): 25/30

| # | English | Translation | Verdict |
|---|---------|-------------|---------|
| 1 | Good morning, everyone, and welcome back. | 早上好,大家好,欢迎回来 | ok |
| 2 | Can you all hear me clearly, or is the sound cutting out again? | 你们能听清楚吗 还是声音又断了 | ok |
| 3 | Before we begin, let's take a moment to settle the mind and simply notice the breath. | 在我们开始之前,让我们花点时间 来冷静一下,然后注意呼吸 | ok |
| 4 | Today I would like to talk about patience, which is one of the six perfections. | 今天,我想谈谈耐心,这是六大完美之一。 | ok |
| 5 | When anger arises, we don't push it away; we look at it with curiosity. | 当愤怒出现时,我们不会把它推开;我们好奇地看待它。 | ok |
| 6 | Okay, so I think we can move on to the next point on the agenda. | 好吧,所以我想我们可以继续讨论议程的下一点。 | ok |
| 7 | Shantideva says that there is no evil like anger and no practice like patience. | 香蒂德瓦说,没有邪恶像愤怒,没有实践像耐心。 | ok |
| 8 | If you have a question, please raise your hand or write it in the chat. | 如果你有问题,请举手或写在聊天中。 | ok |
| 9 | The point is not to stop thinking, but to stop being carried away by our thoughts. | 关键不是停止思考,而是停止被我们的思想所驱散。 | fail: "驱散" (dispersed) for "carried away" |
| 10 | I'm sorry, I didn't catch that, could you repeat the last part? | 对不起 我没听清 你能重复最后一部分吗? | ok |
| 11 | Compassion is the wish that all beings be free from suffering and its causes. | 同情是希望所有生命免受痛苦及其根源的伤害。 | ok |
| 12 | We will take a short break of ten minutes and then continue with the meditation. | 我们将短暂休会十分钟,然后继续默念。 | ok ("默念" (silent recitation) for meditation, borderline) |
| 13 | Sometimes we feel that we have no time to practise, but even five minutes a day makes a difference. | 有时,我们感到没有时间练习,但即使每天5分钟也会产生不同。 | ok |
| 14 | Rinpoche will be teaching in Lyon next month, and the registration is already open. | 林波奇下个月将在里昂教学 注册已经开放 | ok |
| 15 | Let me share my screen so that everybody can see the schedule. | 让我分享我的屏幕 让大家能看到时间表 | ok |
| 16 | Impermanence is not something sad; it is what makes change and growth possible. | 永久性并不是一件可悲的事;正是它使变革和增长成为可能。 | fail: "永久性" (permanence): the opposite of impermanence |
| 17 | Thank you so much for being here tonight, it really means a lot to us. | 非常感谢你今晚能来 这对我们意义重大 | ok |
| 18 | The teacher reminded us that kindness begins with the people closest to us. | 老师提醒我们 仁慈从我们最亲近的人开始 | ok |
| 19 | Who is going to take the notes for this meeting? | 谁来为这次会议做笔记? | ok |
| 20 | Rest your attention lightly on the sound of the bell, and when it fades, rest in the silence. | 注意听钟声 当它消退时 静静地休息 | ok |
| 21 | We still need someone to help with the translation of the prayer booklet. | 我们仍然需要有人来帮忙翻译祈祷小册子 | ok |
| 22 | Please mute your microphone when you are not speaking. | 请在不说话时把麦克风关上 | ok |
| 23 | In the Heart Sutra, form is emptiness and emptiness is also form. | 在心脏苏特拉, 形式是空虚 和空虚也是形式。 | fail: "心脏苏特拉" (cardiac sutra) instead of 心经; sentence garbled |
| 24 | I think there is a misunderstanding, so let me explain it in a different way. | 我想这是个误会,所以让我用不同的方式解释。 | ok |
| 25 | The retreat starts on Friday evening and ends on Sunday after lunch. | 务虚会从星期五晚上开始 午餐后周日结束 | fail: "务虚会" (policy discussion meeting) for "retreat" |
| 26 | When we dedicate the merit, we share whatever goodness came from our practice with everyone. | 当我们奉献功绩时,我们与所有人分享我们实践中的任何善良。 | ok |
| 27 | Honestly, I was a bit nervous at first, but the group made me feel at home. | 说实话,我一开始有点紧张, 但这个团体让我觉得在家里。 | ok (literal) |
| 28 | Does anyone have anything else to add before we close? | 临Τぐ或璶弧盾 | fail: garbage characters |
| 29 | Mind is like the sky, and thoughts are like clouds passing through it. | 心像天空,思想就像云飘过天空 | ok |
| 30 | May all beings be happy, and may we meet again soon. | 愿所有生物都快乐,并很快再相遇。 | ok |
