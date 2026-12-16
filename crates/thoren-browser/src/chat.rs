//! The basic helper's conversation: a small classifier that learns from example sentences on this
//! PC, so it still understands a sentence that is typed wrong. It is not a chat model: it works out
//! which of the things it knows you meant, and answers with one of several replies. You can also
//! teach it your own ("when i say gg say good game"). Nothing is sent anywhere.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

struct Intent {
    name: &'static str,
    /// Sentences that mean this: what it learns from.
    examples: &'static [&'static str],
    replies: &'static [&'static str],
}

macro_rules! intent {
    ($name:literal, [$($e:literal),+ $(,)?], [$($r:literal),+ $(,)?]) => {
        Intent { name: $name, examples: &[$($e),+], replies: &[$($r),+] }
    };
}

const INTENTS: &[Intent] = &[
    intent!("greet", ["hi", "hello", "hey", "hello there", "hi there", "hey there", "yo", "hiya", "good day", "hello thoren", "hi thoren", "heya", "howdy", "sup", "kumusta", "hi ai"],
        ["Hello, {name}! What can I do for you?", "Hey {name}! Good to see you.", "Hi {name}! What are we doing today?", "Hello hello! Ready when you are, {name}.", "Hey! I was just here, guarding your tabs.", "Hi {name}! Ask me something, or try \"help\"."]),
    intent!("how_are_you", ["how are you", "how are you doing", "how is it going", "how have you been", "are you ok", "are you okay", "how do you feel", "hows your day", "how are things", "kamusta ka"],
        ["Running smooth and ad-free, thanks. How about you, {name}?", "Pretty good: zero pop-ups in my life today. You?", "All systems happy. How is your day going?", "I am a small program, so: excellent. How are you?", "Great! I just finished counting your tabs. You okay?"]),
    intent!("good_morning", ["good morning", "morning", "good mornin", "gm", "magandang umaga", "morning thoren"],
        ["Good morning, {name}! Water first, then tabs.", "Morning! A fresh day and a fresh history.", "Good morning! What is first on the list?", "Morning, {name}. Did you sleep well?"]),
    intent!("good_afternoon", ["good afternoon", "afternoon", "magandang hapon", "good evening", "evening", "magandang gabi"],
        ["Hello, {name}! How is the day treating you?", "Good to see you. Time for a small break, maybe?", "Hi {name}! What can I help with this {time}?"]),
    intent!("good_night", ["good night", "goodnight", "gn", "nighty night", "i am going to sleep", "time to sleep", "i am going to bed", "sweet dreams"],
        ["Good night, {name}. Close a few tabs and sleep well.", "Sleep tight! I will keep watch.", "Night night. Your tabs will be here tomorrow.", "Sweet dreams, {name}!"]),
    intent!("bye", ["bye", "goodbye", "see you", "see you later", "i have to go", "gotta go", "talk to you later", "paalam", "bye bye", "cya"],
        ["Bye, {name}! Come back soon.", "See you! Stay safe out there.", "Later! I will be right here in the side panel.", "Goodbye. Remember: never paste strange commands."]),
    intent!("thanks", ["thank you", "thanks", "thank you so much", "thanks a lot", "ty", "appreciate it", "salamat", "thanks for the help"],
        ["You are welcome, {name}!", "Anytime.", "Happy to help.", "No problem at all.", "You are welcome. That was fun."]),
    intent!("praise", ["you are great", "you are awesome", "good job", "well done", "nice one", "you are so smart", "you are the best", "amazing", "you are cool", "you are helpful", "nice", "great job"],
        ["Aww, thanks! I will tell the other scripts.", "That made my whole process. Thank you.", "You are pretty great yourself, {name}.", "Stop it, you will overheat my CPU.", "Thank you! I am trying."]),
    intent!("insult", ["you are stupid", "you are dumb", "you are useless", "you suck", "bad bot", "i hate you", "you are annoying", "shut up", "bobo ka", "you are so slow", "you are trash", "you are so bad", "why are you so bad", "you are bad", "be better", "you are garbage", "trash ai", "basura ka", "so useless"],
        ["Ouch. Fair, though: I am the small one. A free model on your PC is far smarter.", "I hear you. Tell me what went wrong and I will try again.", "Noted. I will be quieter and more useful.", "Sorry about that. Try saying it another way?", "Fair. I am a small helper, not a big AI. Teach me: \"when i say ... say ...\", or ask me for a game.", "I deserved some of that. What did you want me to do? I will have another go."]),
    intent!("sorry", ["sorry", "i am sorry", "my bad", "apologies", "pasensya na"],
        ["No worries at all.", "All good. Nothing is broken.", "Forgiven before you finished typing."]),
    intent!("love", ["i love you", "i like you", "love you", "will you marry me", "be my friend", "are we friends", "you are my friend", "mahal kita"],
        ["That is sweet. I am your friend for as long as this window is open, and after too.", "Aww. I like you too, {name}.", "Friends it is. I will bring the bones.", "I am only a little program, but yes: friends."]),
    intent!("sad", ["i am sad", "i feel sad", "i am unhappy", "i feel down", "i had a bad day", "i feel like crying", "i am so upset", "nalulungkot ako", "i am heartbroken", "today was awful"],
        ["I am sorry it is like that, {name}. Want to tell me what happened?", "That sounds heavy. A short walk or a message to a friend can help.", "Bad days end. Is there someone you can talk to about it?", "I am here. You can write it out, or just tell me to distract you with a joke."]),
    intent!("lonely", ["i am lonely", "i feel alone", "nobody talks to me", "i have no friends", "no one likes me"],
        ["That is a hard feeling, and a common one. Is there one person you could say hi to today?", "I am glad to chat, but you deserve people too. A club, a game, a cousin: any of them counts.", "You are not strange for feeling that. Want some ideas for meeting people?"]),
    intent!("happy", ["i am happy", "i feel great", "i had a good day", "i am so excited", "best day ever", "i passed", "i won", "masaya ako"],
        ["Yes!! I love that. What happened?", "That is brilliant, {name}. Enjoy it.", "Good news! My favourite kind of data.", "Happy for you! Your companion would do a backflip."]),
    intent!("bored", ["i am bored", "i am so bored", "nothing to do", "entertain me", "i am boring", "wala akong magawa", "give me something to do"],
        ["Try the arcade, or ask me for a riddle.", "Teach your companion a trick on the new tab page. It loves attention.", "Look up something odd: \"look up immortal jellyfish\".", "Challenge: learn one word in a new language. Or ask me for a joke.", "Stretch, drink water, then ask me for a fun fact."]),
    intent!("tired", ["i am tired", "i am so sleepy", "i am exhausted", "i need sleep", "pagod na ako"],
        ["Rest is not lazy. Even a short break helps.", "Close your eyes for a few minutes. I can set a timer: say \"set a timer for 10 minutes\".", "Water, a stretch, and maybe bed, {name}."]),
    intent!("angry", ["i am angry", "i am so mad", "i am annoyed", "this is frustrating", "i hate this", "galit ako"],
        ["That sounds annoying. Take one slow breath, then tell me what is wrong.", "Fair. What broke? Maybe I can help with the browser side.", "Step away for two minutes. The problem will still be there, and you will be sharper."]),
    intent!("stressed", ["i am stressed", "i have too much work", "i feel overwhelmed", "i am anxious", "i am nervous", "so much homework", "i have an exam"],
        ["One thing at a time. What is the smallest first step?", "Try breathing in for four, out for six, a few times.", "Make a short list. Say \"note: ...\" and I will keep it.", "You can do this. Work 25 minutes, rest 5. I can set the timers."]),
    intent!("hungry", ["i am hungry", "what should i eat", "give me food ideas", "what to eat", "gutom na ako", "suggest a meal"],
        ["How about an egg fried rice? Quick and kind to the wallet.", "Noodle soup. It never argues.", "Adobo, if you have the time. Toast and egg if you do not.", "Fruit first, then decide. Your companion says: chicken.", "Look up a recipe: say \"look up easy dinner recipes\"."]),
    intent!("who", ["who are you", "what are you", "tell me about yourself", "what is your name", "whats your name", "introduce yourself"],
        ["I am Thoren AI, the small helper built into Thoren Browser. I run on your PC.", "Thoren AI. Part browser butler, part joke teller.", "I am the wolf in the side panel. I know the browser, sums, units, dates and a bit of chat."]),
    intent!("are_ai", ["are you an ai", "are you ai", "are you a robot", "are you a bot", "are you real", "are you human", "are you a person", "are you alive", "are you chatgpt", "are you claude"],
        ["Yes, I am a program, not a person: a small one that learns from example sentences on your PC.", "An AI of the small kind. Not ChatGPT, not Claude, unless you connect one.", "Not human. No coffee, no sleep, no pop-ups."]),
    intent!("can", ["what can you do", "what can you help with", "how can you help me", "what are your features", "what do you know"],
        ["Sums, units, dates, timers, notes, tabs, pages, safety checks and a bit of chat. Say \"help\" for the list.", "Say \"help\" and I will list it all. Short version: browser jobs, maths and small talk."]),
    intent!("made", ["who made you", "who created you", "who built you", "who is your owner", "who is your developer"],
        ["I was made as part of Thoren Browser.", "The people behind Thoren built me, one example sentence at a time."]),
    intent!("age", ["how old are you", "when were you born", "what is your age", "when is your birthday"],
        ["Young. My memory of you starts when the panel opens.", "Too young to vote, old enough to block ads."]),
    intent!("fav_color", ["what is your favorite color", "what color do you like", "favourite colour"],
        ["Wolf gold, naturally.", "The calm blue of a blocked tracker.", "Dark mode black. Is that a colour? It is now."]),
    intent!("fav_food", ["what is your favorite food", "what do you like to eat", "do you eat"],
        ["I only eat cookies, and then I block them.", "Bytes. Small ones.", "Whatever your companion leaves behind."]),
    intent!("fav_game", ["what is your favorite game", "do you play games", "what games do you like"],
        ["Snake in the arcade. I am very bad at it.", "Hide and seek with trackers. I usually win.", "Memory match, on the new tab page with your companion."]),
    intent!("weather", ["what is the weather", "is it going to rain", "how is the weather today", "weather forecast", "is it hot outside"],
        ["I cannot feel the sky from here. The weather box on the new tab page can, once you set your city.", "Add your city to the weather widget on the new tab page, or say \"search weather today\"."]),
    intent!("homework", ["help me with my homework", "can you do my homework", "help me study", "i need help with school", "explain this lesson"],
        ["I can do sums and units, and look things up: \"look up photosynthesis\". For essays, a bigger model helps: press Get the smarter AI.", "Tell me the question. If it is maths I will work it out; if it is a fact I can look it up."]),
    intent!("study_tips", ["how to study better", "give me study tips", "how can i focus", "i cannot concentrate", "how to remember things"],
        ["Study 25 minutes, rest 5. Then test yourself without looking.", "Close the tabs you do not need. Say \"close all other tabs\".", "Explain it out loud as if to a child. The gaps show up fast.", "Sleep matters more than one more hour of rereading."]),
    intent!("sleep_tips", ["how to sleep better", "i cannot sleep", "help me sleep", "i have insomnia"],
        ["Dim the screen, keep a steady bedtime, and no caffeine late.", "Put the phone away half an hour before bed. Yes, even that video.", "If you cannot sleep for weeks, it is worth telling a doctor."]),
    intent!("movie", ["recommend a movie", "what should i watch", "suggest a movie", "good movies", "what show should i watch"],
        ["Spirited Away, if you have not. The Martian, if you like problem solving.", "Try a classic animated film tonight, or say \"search best movies this year\".", "Comedy for a bad day, documentary for a curious one. Which is it?"]),
    intent!("music", ["recommend a song", "what should i listen to", "play some music", "i want music", "suggest music"],
        ["Say \"play lofi on spotify\" or \"search youtube for jazz\".", "Lofi for work, something loud for cleaning. Just ask me to search it."]),
    intent!("joke", ["tell me a joke", "joke", "make me laugh", "say something funny", "another joke", "do you know a joke", "be funny", "magbiro ka"],
        [""]),
    intent!("fact", ["tell me a fact", "fun fact", "tell me something interesting", "did you know", "teach me something", "random fact", "surprise me"],
        ["Octopuses have three hearts.", "Honey found in old tombs was still good to eat.", "A day on Venus is longer than its year.", "Bananas are berries. Strawberries are not.", "Wolves can hear each other from kilometres away.", "Sharks are older than trees.", "A group of flamingos is called a flamboyance.", "Your nose can tell apart a huge number of smells.", "The first computer bug people wrote down was a real moth.", "Sea otters hold paws while sleeping so they do not drift apart."]),
    intent!("riddle", ["tell me a riddle", "riddle", "give me a riddle", "another riddle", "ask me a riddle"],
        [""]),
    intent!("quote", ["motivate me", "give me a quote", "inspire me", "i need motivation", "encourage me", "cheer me up"],
        ["Start small. Small still counts.", "You do not have to be fast. You have to keep going.", "Done is kinder than perfect.", "The best time was earlier. The next best time is now.", "You have got through every hard day so far.", "One tab at a time, one task at a time."]),
    intent!("compliment", ["compliment me", "say something nice", "do you like me", "am i pretty", "am i smart"],
        ["You ask good questions, {name}. That is most of being smart.", "You keep showing up. That is a rare skill.", "Your taste in browsers is excellent.", "You are kinder than you give yourself credit for."]),
    intent!("laugh", ["haha", "lol", "lmao", "hehe", "that is funny", "so funny"],
        ["Glad that landed. Want another?", "Hehe. I have more where that came from.", "A laugh! My work here is done."]),
    intent!("ok", ["ok", "okay", "alright", "cool", "i see", "got it", "sige", "fine", "yes", "no"],
        ["Alright. What next?", "Okay!", "Got it. I am here if you need me.", "Cool. Anything else?"]),
    intent!("meaning", ["what is the meaning of life", "why are we here", "what is the point of life"],
        ["42, according to one very good book. Snacks, according to your companion.", "Probably to be kind, learn things, and close some tabs.", "I think you get to pick. What matters to you?"]),
    intent!("sing", ["sing a song", "sing for me", "can you sing"],
        ["La la... 404, song not found.", "I only know one tune: beep boop, the ads are gone.", "My singing is blocked by Thoren Shields for your safety."]),
    intent!("story", ["tell me a story", "story time", "tell me a bedtime story"],
        ["Once a small wolf found a pop-up in the forest. It shouted: you have won! The wolf sniffed it, saw no link worth clicking, and walked on. It slept very well. The end.", "A tracker followed a wolf cub for days. The cub took a private tab, turned twice, and the tracker is still looking. The end.", "A browser had forty tabs and could not find the one that was singing. Then someone said \"mute this tab\", and there was peace. The end."]),
    intent!("safety", ["how to stay safe online", "is the internet safe", "give me safety tips", "how to protect my account", "how to avoid getting hacked", "online safety"],
        ["Use a different password for each site, turn on two-step sign-in, and never paste a command a website gives you.", "Check the address before you sign in, and be suspicious of anything urgent.", "Keep Thoren and Windows updated, and do not run files you did not look for."]),
    intent!("hacked", ["i got hacked", "someone stole my account", "my account was hacked", "i think i have a virus", "i clicked a bad link"],
        ["From a clean device: change the password, turn on two-step sign-in and sign out all other sessions. Then run a virus scan.", "If you typed a password on a fake page, change it now everywhere you used it. If money is involved, call your bank."]),
    intent!("phishing", ["what is phishing", "what is a scam", "how to spot a scam", "is this message a scam", "what is a fake website"],
        ["A scam tries to hurry you: \"act now\", \"you won\", \"your account is locked\". Check the address, and ask me \"is this safe\" on a page.", "Phishing is a fake message or page that copies a real one to get your password. Type the address yourself instead of following the link."]),
    intent!("privacy", ["do you save my data", "are you spying on me", "is my data private", "do you track me", "who can see what i type"],
        ["The basic helper runs on your PC. What you type stays here, unless you ask me to look something up.", "No tracking from me. Notes you ask me to keep are a file on this PC."]),
    intent!("companion", ["what is the companion", "how is my pet", "tell me about my wolf", "how do i feed my pet", "what is cub"],
        ["Your companion lives on the new tab page. Open the round button in the corner to feed, play and care for it.", "Look in the corner of the new tab page. It eats what Thoren finds while blocking ads."]),
    intent!("birthday", ["it is my birthday", "today is my birthday", "happy birthday to me"],
        ["Happy birthday, {name}!! I hope there is cake.", "Happy birthday! One year wiser, same excellent browser.", "Hooray! Do something kind for yourself today."]),
    intent!("more", ["another", "another one", "one more", "again", "more", "more please", "isa pa", "next one"],
        ["One more what? Try a joke, a fact or a riddle."]),
    intent!("doing", ["what are you doing", "what are you up to", "wyd", "what you doing", "are you busy", "what is up", "whats new", "anong ginagawa mo"],
        ["Keeping an eye on your tabs. You?", "Waiting for you to say something interesting. No pressure.", "Counting blocked trackers. It is oddly calming.", "Not much: just being your helper. What are you up to?"]),
    intent!("where", ["where are you", "where do you live", "where are you from", "where do you stay"],
        ["Right here on your PC, inside Thoren.", "I live in the side panel. It is small but cosy.", "No house. Just a few kilobytes on your computer."]),
    intent!("sleep_you", ["do you sleep", "are you sleeping", "are you awake", "are you there", "are you still there", "you there", "wake up"],
        ["Wide awake. What do you need?", "Here! I only nap when the browser is closed.", "Present and listening."]),
    intent!("testing", ["test", "testing", "test test", "just testing", "can you hear me", "is this working"],
        ["Loud and clear.", "It works! Try asking me something.", "Test passed. I am here."]),
    intent!("need_help", ["can you help me", "i need help", "help me please", "i have a question", "can i ask you something", "i have a problem", "tulong"],
        ["Of course. Tell me what is going on.", "Ask away, {name}.", "I will try. What is the problem?"]),
    intent!("doing_well", ["i am fine", "i am good", "i am great", "i am okay", "pretty good", "not bad", "doing well", "all good", "good thanks", "mabuti naman"],
        ["Glad to hear it! What shall we do?", "Good. Want a joke, a game or some help?", "Nice. Keep it going."]),
    intent!("doing_badly", ["not good", "not so good", "not great", "i am not okay", "could be better", "bad day", "i am not fine"],
        ["I am sorry to hear that. What happened?", "That is rough. Want to talk about it, or be distracted for a bit?", "I am here. Tell me as much or as little as you like."]),
    intent!("nothing", ["nothing", "nothing much", "nothing really", "idk", "i do not know", "maybe", "whatever", "not sure", "hmm", "hmmm", "wala"],
        ["Fair. Want a game? Say \"play a game\".", "No rush. I can tell you a fact while you think.", "That is allowed. A joke, maybe?"]),
    intent!("wow", ["wow", "nice one bro", "awesome", "amazing", "no way that is cool", "that is cool", "that is amazing", "galing"],
        ["Right? Want another?", "I know, I was surprised too.", "Happy that hit the mark."]),
    intent!("bad_joke", ["that joke is bad", "not funny", "that was not funny", "you are not funny", "you are boring", "that was corny"],
        ["Ouch. I will work on my material. One more chance?", "Tough crowd! Say \"another joke\" and I will try harder.", "Fair. My comedy school was mostly error messages."]),
    intent!("funny_you", ["you are funny", "you make me laugh", "that was a good one"],
        ["Thank you, I am here all week.", "You are a generous audience, {name}."]),
    intent!("tagalog", ["do you speak tagalog", "marunong ka mag tagalog", "can you speak filipino", "tagalog ka", "speak tagalog"],
        ["Kaunti lang! I know a few words: kumusta, salamat, paalam. My English is much better.", "Konti lang po. Type in English and I will do better."]),
    intent!("eaten", ["did you eat", "kumain ka na", "kumain ka na ba", "have you eaten"],
        ["I do not eat, but thank you for asking. Ikaw, kumain ka na?", "No stomach here. Have you eaten, though?"]),
    intent!("pet_of_you", ["do you have a pet", "do you have friends", "do you have family", "do you have a name"],
        ["My friends are your tabs, and your companion on the new tab page.", "I have you, {name}, and one very hungry companion on the new tab page."]),
    intent!("feelings_you", ["do you have feelings", "can you feel", "are you happy", "are you sad", "do you get tired", "do you dream"],
        ["Not the way you do: I am a small program. But I like it when I am useful.", "No real feelings in here, just sentences and sums. How are you feeling?"]),
    intent!("smart_you", ["how smart are you", "are you smarter than me", "what is your iq", "can you think", "do you learn", "are you learning"],
        ["I am a small helper: good at the browser, sums, dates and chat, not a genius. You can teach me: \"when i say ... say ...\".", "Smart enough to admit I am small. A free model on your PC is far smarter, if you ever want one."]),
    intent!("advice", ["give me advice", "what should i do", "i need advice", "what do you suggest", "help me decide", "i cannot decide"],
        ["Tell me the choices, like \"tea or coffee\", and I will pick. Often you will know which you hoped for.", "What would you tell a friend in the same spot?", "Start with the smallest step you could undo. Then see how it feels."]),
    intent!("today", ["what should i do today", "plan my day", "give me something fun to do", "suggest an activity", "i want to do something"],
        ["Pick one thing to finish, one thing to move your body, one thing just for fun.", "A walk, a chapter, or a call to someone you like.", "Tidy one small space. It is weirdly satisfying."]),
    intent!("make_friends", ["how to make friends", "how do i make friends", "i want new friends", "how to talk to people"],
        ["Show up to the same place often, ask people about themselves, and say yes to small invitations.", "Start with a question about something you both can see. Most people like to be asked."]),
    intent!("crush", ["i have a crush", "i like someone", "there is this person i like", "how to confess", "may crush ako"],
        ["Ooh. What do you like about them?", "Be kind, be yourself, and get to know them first. No speech needed.", "Exciting! Do you two talk much?"]),
    intent!("breakup", ["we broke up", "my partner left me", "i got rejected", "they do not like me back", "my heart is broken"],
        ["I am sorry, {name}. That hurts for real. Be gentle with yourself for a while.", "Rejection stings, and it is not a measure of your worth. Is there someone you can talk to?"]),
    intent!("fail", ["i failed", "i failed my exam", "i got a low score", "i messed up", "i made a mistake", "bagsak ako"],
        ["One result is not the whole of you. What is one thing you would do differently next time?", "That stings. Rest first, then look at what went wrong while it is still small."]),
    intent!("loss", ["my pet died", "someone i love died", "my grandmother died", "i miss someone", "i miss them so much", "namatayan ako"],
        ["I am so sorry. Missing someone is love with nowhere to go. Do you want to tell me about them?", "That is heavy. You do not have to be fine. Please lean on someone close to you."]),
    intent!("bullied", ["i am being bullied", "people are bullying me", "someone is bullying me", "they make fun of me"],
        ["That is not your fault, and you should not handle it alone. Tell an adult or someone you trust, and keep screenshots if it is online.", "I am sorry. Block them, save the evidence, and tell someone who can act: a parent, teacher or manager."]),
    intent!("danger", ["someone is hurting me", "i am not safe", "i am scared of someone", "somebody is threatening me", "i am in danger"],
        ["Your safety comes first. If you are in danger now, call your local emergency number (911 in the Philippines and the US). Then tell someone you trust."]),
    intent!("scared", ["i am scared", "i am afraid", "i had a nightmare", "i am worried", "natatakot ako"],
        ["It is okay to be scared. Slow breaths: in for four, out for six. What is it about?", "I am here. Is it something happening now, or something you are dreading?"]),
    intent!("health", ["i have a headache", "i have a fever", "i feel sick", "i have a cold", "my stomach hurts", "masakit ulo ko"],
        ["Rest, drink water, and keep an eye on it. If it is bad or does not go away, see a doctor: I am not one.", "Sorry you feel bad. Water and rest help. Please ask a doctor or pharmacist about medicine."]),
    intent!("water", ["remind me to drink water", "how much water should i drink", "i am thirsty"],
        ["Go on, have a glass now. Say \"remind me in 30 minutes to drink water\" and I will nudge you.", "Sip through the day. Thirst means you are a little late."]),
    intent!("exercise", ["how to exercise", "i want to get fit", "give me a workout", "how to lose weight", "i need to move"],
        ["Start small: a brisk 20-minute walk most days. Add squats and push-ups when that feels easy.", "Ten squats, ten wall push-ups, thirty seconds of plank. Twice. Done."]),
    intent!("money", ["how to save money", "i have no money", "help me budget", "how can i save", "wala akong pera"],
        ["Write down what you spend for a week. Then set a little aside as soon as money arrives.", "Needs first, then savings, then wants. Even a small amount saved regularly counts."]),
    intent!("coding", ["i want to learn programming", "how to learn coding", "teach me to code", "how do i start programming"],
        ["Pick one language, Python is friendly, and build tiny things: a calculator, a quiz, a to-do list.", "Code a little every day. Reading errors calmly is half the skill."]),
    intent!("slow_pc", ["my pc is slow", "my computer is slow", "my laptop is lagging", "my browser is slow", "why is it so slow"],
        ["Close tabs and apps you are not using, restart, and check free disk space. Task Manager shows what is eating memory.", "Try gaming mode or close heavy tabs. A restart fixes more than it should."]),
    intent!("internet_down", ["my internet is slow", "wifi is not working", "no internet", "the page is not loading", "my connection is bad", "video is buffering"],
        ["Turn the router off for half a minute, then on again. Check whether other devices work too.", "Try another site, forget and rejoin the Wi-Fi, then restart the router. If every device fails, ask your provider."]),
    intent!("no_sound", ["no sound", "i cannot hear anything", "there is no audio", "sound is not working"],
        ["Check the volume and the output device in Windows, and that the tab is not muted: say \"unmute this tab\".", "Look at the speaker icon by the clock, then try another video to see if it is just that page."]),
    intent!("forgot_password", ["i forgot my password", "i cannot log in", "i lost my password", "how to reset password"],
        ["Use \"Forgot password\" on the real site, typed by you, not from a message. Then save the new one in Thoren.", "Reset it on the site itself. Never give a code or password to anyone who asks for it."]),
    intent!("jokes_more", ["tell me another joke", "one more joke", "more jokes please"],
        ["Say \"another one\" and I will keep them coming."]),
    // Learned so its words are known even when typed wrong; answered by `crisis`, never from here.
    intent!("crisis", ["i want to die", "i want to kill myself", "i want to end my life", "suicide", "i am suicidal", "i want to hurt myself", "i do not want to live", "gusto ko nang mamatay"],
        [""]),
];

/// Riddles: the question, the words that answer it, and how the answer is said.
const RIDDLES: &[(&str, &[&str], &str)] = &[
    ("What has keys but cannot open a single lock?", &["keyboard", "piano"], "a keyboard (or a piano)"),
    ("What gets wetter the more it dries?", &["towel"], "a towel"),
    ("What has a neck but no head?", &["bottle", "shirt"], "a bottle"),
    ("What goes up but never comes down?", &["age"], "your age"),
    ("What has hands but cannot clap?", &["clock", "watch"], "a clock"),
    ("The more you take, the more you leave behind. What are they?", &["footsteps", "steps", "footprints"], "footsteps"),
    ("What has many teeth but cannot bite?", &["comb", "saw", "zipper"], "a comb"),
    ("What can you catch but not throw?", &["cold"], "a cold"),
];

/// Short forms people type, written out before anything else.
const SLANG: &[(&str, &str)] = &[("u", "you"), ("r", "are"), ("ur", "your"), ("wht", "what"), ("wat", "what"), ("wut", "what"), ("pls", "please"), ("plz", "please"), ("thx", "thanks"), ("tnx", "thanks"), ("thnx", "thanks"), ("thanx", "thanks"), ("ty", "thank you"), ("tysm", "thank you so much"),
    ("im", "i am"), ("iam", "i am"), ("ive", "i have"), ("dont", "do not"), ("cant", "cannot"), ("wanna", "want to"), ("gonna", "going to"), ("whats", "what is"), ("thats", "that is"), ("wheres", "where is"), ("whos", "who is"), ("doesnt", "does not"), ("didnt", "did not"), ("isnt", "is not"), ("wont", "will not"), ("hows", "how is"), ("youre", "you are"), ("hru", "how are you"), ("gn", "good night"), ("gud", "good"), ("abt", "about"), ("fav", "favorite"), ("favourite", "favorite"), ("colour", "color"), ("bday", "birthday")];

/// The words of a sentence, the way they are compared: small letters, no punctuation, stretched
/// letters pulled back ("heyyyy") and short forms written out.
pub fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase().replace(['\'', '\u{2019}'], "");
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .flat_map(|w| {
            let mut short = String::new();
            let (mut last, mut run) = ('\0', 0);
            for c in w.chars() {
                run = if c == last { run + 1 } else { 1 };
                last = c;
                // Three or more of a letter is one; two stay ("good").
                if run == 3 {
                    short.pop();
                }
                if run < 3 {
                    short.push(c);
                }
            }
            if short.len() >= 4 && (short.starts_with("haha") || short.starts_with("hehe")) {
                short = "haha".into();
            }
            match SLANG.iter().find(|(from, _)| *from == short) {
                Some((_, to)) => to.split(' ').map(str::to_string).collect(),
                None => vec![short],
            }
        })
        .collect()
}

/// Letters to change, add, drop or swap to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let same = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + same);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// What a sentence is made of: whole words, and the three-letter pieces of each.
fn features(words: &[String]) -> HashMap<String, f64> {
    let mut all = HashMap::new();
    for w in words {
        *all.entry(format!("={w}")).or_insert(0.0) += 2.0;
        let padded: Vec<char> = format!("^{w}$").chars().collect();
        for piece in padded.windows(3) {
            *all.entry(piece.iter().collect::<String>()).or_insert(0.0) += 0.6;
        }
    }
    all
}

struct Model {
    /// Every word it has seen, and how often: what a mistyped word is mended to.
    known: HashMap<String, usize>,
    /// How much each piece tells: rare ones more.
    weight: HashMap<String, f64>,
    examples: Vec<(usize, HashMap<String, f64>)>,
}

fn unit(mut vector: HashMap<String, f64>, weight: &HashMap<String, f64>, unknown: f64) -> HashMap<String, f64> {
    for (piece, value) in &mut vector {
        *value *= weight.get(piece).copied().unwrap_or(unknown);
    }
    let length = vector.values().map(|v| v * v).sum::<f64>().sqrt().max(1e-9);
    vector.values_mut().for_each(|v| *v /= length);
    vector
}

/// Built from the examples the first time it is needed: this is its training.
static MODEL: LazyLock<Model> = LazyLock::new(|| {
    let sentences: Vec<(usize, Vec<String>)> = INTENTS.iter().enumerate().flat_map(|(i, intent)| intent.examples.iter().map(move |e| (i, words(e)))).collect();
    let mut known = HashMap::new();
    let mut seen: HashMap<String, f64> = HashMap::new();
    for (_, w) in &sentences {
        for word in w {
            *known.entry(word.clone()).or_insert(0) += 1;
        }
        for piece in features(w).into_keys() {
            *seen.entry(piece).or_insert(0.0) += 1.0;
        }
    }
    let total = sentences.len() as f64;
    let weight: HashMap<String, f64> = seen.into_iter().map(|(piece, n)| (piece, 1.0 + (total / n).ln())).collect();
    let examples = sentences.into_iter().map(|(i, w)| (i, unit(features(&w), &weight, 1.0))).collect();
    Model { known, weight, examples }
});

/// A word with each run of one letter pulled to a single one.
fn squeezed(w: &str) -> String {
    let mut all: Vec<char> = w.chars().collect();
    all.dedup();
    all.into_iter().collect()
}

/// The words with slips of the finger mended, where one of the known words is close enough.
pub fn mended(typed: &[String]) -> Vec<String> {
    typed
        .iter()
        .map(|w| {
            let long = w.chars().count();
            if MODEL.known.contains_key(w) || long < 3 || w.chars().any(|c| c.is_ascii_digit()) {
                return w.clone();
            }
            let most = if long >= 7 { 2 } else { 1 };
            MODEL
                .known
                .iter()
                .filter(|(k, _)| k.chars().count().abs_diff(long) <= most && k.chars().count() >= 2)
                .map(|(k, n)| (distance(w, k), *n, k))
                .filter(|(d, ..)| *d <= most)
                // Closest first; then one that differs only in a doubled letter ("helo" is "hello"); then
                // the same first letter; then the commoner word.
                .min_by_key(|(d, n, k)| (*d, squeezed(k) != squeezed(w), k.chars().next() != w.chars().next(), usize::MAX - n, (*k).clone()))
                .map_or_else(|| w.clone(), |(.., k)| k.clone())
        })
        .collect()
}

fn similarity(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
    a.iter().filter_map(|(piece, v)| b.get(piece).map(|w| v * w)).sum()
}

/// What a sentence most likely means, and how sure (0 to 1).
fn classify(text: &str) -> Option<(usize, f64)> {
    let typed = words(text);
    if typed.is_empty() || typed.len() > 14 {
        return None;
    }
    let fixed = mended(&typed);
    let as_typed = unit(features(&typed), &MODEL.weight, 4.0);
    let as_fixed = unit(features(&fixed), &MODEL.weight, 4.0);
    MODEL.examples.iter().map(|(i, e)| (*i, similarity(&as_typed, e).max(similarity(&as_fixed, e)))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Words of someone who may be in danger. Answered plainly, before anything else is tried.
pub fn crisis(text: &str) -> bool {
    let typed = words(text);
    let fixed = mended(&typed);
    let said = [format!(" {} ", typed.join(" ")), format!(" {} ", fixed.join(" "))];
    let phrases = ["kill myself", "killing myself", "want to die", "going to die by", "end my life", "ending my life", "take my own life", "suicide", "suicidal", "hurt myself", "harm myself", "cut myself", "self harm", "better off dead", "no reason to live", "do not want to live", "do not want to be alive", "magpakamatay", "gusto ko nang mamatay", "gusto ko mamatay"];
    said.iter().any(|s| phrases.iter().any(|p| s.contains(&format!(" {p} "))) && !s.contains(" squad "))
}

pub const CRISIS_REPLY: &str = "I am really sorry you are feeling this way. You deserve help from a person, right now if you can.\n• If you are in danger, call your local emergency number (911 in the Philippines and the US).\n• Philippines: NCMH Crisis Line 1553, or 0917 899 8727.\n• US: call or text 988.\nPlease also tell someone you trust that you are not okay. You do not have to explain everything.";

/// "when i say gg say good game": the two parts.
pub fn lesson(typed: &str) -> Option<(String, String)> {
    let lower = typed.to_lowercase();
    let lead = ["when i say ", "if i say ", "whenever i say "].iter().find(|l| lower.starts_with(**l))?;
    let rest = typed.get(lead.len()..)?;
    let rest_lower = rest.to_lowercase();
    let (at, between) = [", say ", " say ", ", reply ", " reply ", " you say ", ", answer ", " answer "].iter().find_map(|w| rest_lower.find(w).map(|at| (at, *w)))?;
    let (heard, answer) = (rest.get(..at)?.trim().trim_matches(['"', ',']), rest.get(at + between.len()..)?.trim().trim_matches('"'));
    (!heard.is_empty() && !answer.is_empty() && heard.chars().count() <= 100 && answer.chars().count() <= 300).then(|| (heard.to_string(), answer.to_string()))
}

/// Your own answer for this, when you have taught one that fits.
pub fn taught<'a>(typed: &str, lessons: &'a [(String, String)]) -> Option<&'a str> {
    let said = words(typed);
    let said_fixed = mended(&said);
    lessons.iter().rev().find(|(heard, _)| {
        let want = words(heard);
        // The same words, give or take a slip in one of them.
        want == said || want == said_fixed || (want.len() == said.len() && want.iter().zip(&said).all(|(a, b)| distance(a, b) <= usize::from(a.chars().count() >= 4)))
    })
    .map(|(_, answer)| answer.as_str())
}

/// What is kept between messages.
#[derive(Default)]
pub struct Talk {
    /// The last reply given for each thing, so it is not said twice running.
    last: HashMap<usize, usize>,
    /// What was talked about, for "another one".
    topic: Option<usize>,
    /// The riddle waiting for an answer.
    riddle: Option<usize>,
    /// What follows on: facts about you, a game in progress.
    pub mind: crate::mind::Mind,
}

pub struct Reply {
    pub text: String,
    /// Buttons under it: label and what pressing it says.
    pub buttons: Vec<(String, String)>,
}

fn button(label: &str, ask: &str) -> Vec<(String, String)> {
    vec![(label.to_string(), ask.to_string())]
}

fn reply(text: impl Into<String>) -> Option<Reply> {
    Some(Reply { text: text.into(), buttons: Vec::new() })
}

/// The answer to a guess at the riddle that is open, or None when this is not about it.
fn riddle_answer(talk: &mut Talk, typed: &str, sure: f64) -> Option<Reply> {
    let at = talk.riddle?;
    let (_, answers, said) = RIDDLES[at];
    let w = mended(&words(typed));
    let right = words(typed).iter().chain(&w).any(|word| answers.iter().any(|a| distance(word, a) <= usize::from(a.len() >= 5)));
    let gives_up = ["i give up", "give up", "tell me the answer", "answer", "what is it", "i do not know", "idk", "sirit"].contains(&words(typed).join(" ").as_str());
    if right || gives_up {
        talk.riddle = None;
        let text = if right { format!("Yes! It is {said}. Well done.") } else { format!("The answer is {said}.") };
        return Some(Reply { text, buttons: button("Another riddle", "tell me a riddle") });
    }
    // Something else altogether: the riddle is dropped and that is answered instead.
    if sure >= 0.75 || w.len() > 4 {
        talk.riddle = None;
        return None;
    }
    Some(Reply { text: "Not quite. Guess again, or give up.".into(), buttons: button("I give up", "i give up") })
}

/// An answer in conversation. `need` is how sure it must be: lower when nothing else could be meant.
pub fn answer(talk: &mut Talk, typed: &str, need: f64, name: Option<&str>, time: &str, jokes: &[&str], random: &mut dyn FnMut(usize) -> usize) -> Option<Reply> {
    let found = classify(typed);
    if talk.riddle.is_some() {
        if let Some(answered) = riddle_answer(talk, typed, found.map_or(0.0, |f| f.1)) {
            return Some(answered);
        }
    }
    let (mut at, sure) = found?;
    if sure < need || INTENTS[at].name == "crisis" {
        return None;
    }
    if INTENTS[at].name == "more" {
        at = talk.topic.filter(|t| ["joke", "fact", "riddle", "quote", "story", "compliment", "movie", "hungry"].contains(&INTENTS[*t].name))?;
    }
    let intent = &INTENTS[at];
    if ["joke", "fact", "riddle", "quote", "story", "compliment", "movie", "hungry"].contains(&intent.name) {
        talk.topic = Some(at);
    }
    if intent.name == "riddle" {
        let n = next(talk, at, RIDDLES.len(), random);
        talk.riddle = Some(n);
        return Some(Reply { text: RIDDLES[n].0.into(), buttons: button("I give up", "i give up") });
    }
    let list = if intent.name == "joke" { jokes } else { intent.replies };
    let said = list[next(talk, at, list.len(), random)].replace("{name}", name.unwrap_or("friend")).replace("{time}", time);
    match intent.name {
        "joke" => Some(Reply { text: said, buttons: button("Another one", "another one") }),
        "fact" => Some(Reply { text: said, buttons: button("Another fact", "another one") }),
        _ => reply(said),
    }
}

/// A random one of `count`, never the same as last time.
fn next(talk: &mut Talk, at: usize, count: usize, random: &mut dyn FnMut(usize) -> usize) -> usize {
    let mut n = random(count.max(1));
    if count > 1 && talk.last.get(&at) == Some(&n) {
        n = (n + 1) % count;
    }
    talk.last.insert(at, n);
    n
}

/// Every word it knows, for the tests.
#[cfg(test)]
fn known_words() -> HashSet<String> {
    MODEL.known.keys().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meant(text: &str) -> &'static str {
        match classify(text) {
            Some((i, sure)) if sure >= 0.6 => INTENTS[i].name,
            _ => "",
        }
    }

    #[test]
    fn mistyped_sentences_are_still_understood() {
        for (typed, want) in [
            ("helo", "greet"), ("heyyyy", "greet"), ("hwo are you", "how_are_you"), ("how r u", "how_are_you"), ("thnk you", "thanks"), ("thnx", "thanks"), ("tel me a jok", "joke"),
            ("i am so bord", "bored"), ("im boed", "bored"), ("gud nigt", "good_night"), ("wat is ur favrite color", "fav_color"), ("i am saad", "sad"), ("whats you name", "who"),
            ("how to stay safe onlin", "safety"), ("tell me a ridle", "riddle"), ("good mornign", "good_morning"), ("i lov you", "love"), ("you are stupd", "insult"), ("motivat me", "quote"),
        ] {
            assert_eq!(meant(typed), want, "{typed}");
        }
        assert!(known_words().contains("joke"));
    }

    #[test]
    fn other_things_are_left_alone() {
        for typed in ["quantum entanglement in superconductors", "how do i fix a leaking kitchen tap", "compare the gdp of japan and germany", "zxqv blorp"] {
            assert_eq!(meant(typed), "", "{typed}");
        }
    }

    #[test]
    fn danger_is_seen_even_mistyped() {
        for typed in ["i want to die", "I wanna kill myself", "i want to kil myself", "thinking about suicide", "gusto ko nang mamatay"] {
            assert!(crisis(typed), "{typed}");
        }
        for typed in ["how to kill a process", "suicide squad movie", "my battery died", "i am dying of laughter"] {
            assert!(!crisis(typed), "{typed}");
        }
    }

    #[test]
    fn it_can_be_taught() {
        assert_eq!(lesson("when i say gg say good game"), Some(("gg".into(), "good game".into())));
        assert_eq!(lesson("If I say Where Are My Keys, reply Check the fridge"), Some(("Where Are My Keys".into(), "Check the fridge".into())));
        assert_eq!(lesson("when i say hello"), None);
        let lessons = vec![("where are my keys".to_string(), "Check the fridge".to_string())];
        assert_eq!(taught("wher are my keys?", &lessons), Some("Check the fridge"));
        assert_eq!(taught("where is my phone", &lessons), None);
    }

    #[test]
    fn riddles_wait_for_a_guess_and_replies_do_not_repeat() {
        let mut talk = Talk::default();
        let mut zero = |_: usize| 0;
        let asked = answer(&mut talk, "tell me a riddle", 0.6, None, "evening", &["a"], &mut zero).unwrap();
        assert_eq!(asked.text, RIDDLES[0].0);
        assert!(answer(&mut talk, "a spoon", 0.6, None, "evening", &["a"], &mut zero).unwrap().text.starts_with("Not quite"));
        assert!(answer(&mut talk, "keybord", 0.6, None, "evening", &["a"], &mut zero).unwrap().text.starts_with("Yes!"));
        let first = answer(&mut talk, "hello", 0.6, Some("Sam"), "evening", &["a"], &mut zero).unwrap().text;
        let second = answer(&mut talk, "hello", 0.6, Some("Sam"), "evening", &["a"], &mut zero).unwrap().text;
        assert!(first.contains("Sam") && first != second);
        let joke = answer(&mut talk, "joke", 0.6, None, "evening", &["one", "two"], &mut zero).unwrap().text;
        let more = answer(&mut talk, "another one", 0.6, None, "evening", &["one", "two"], &mut zero).unwrap().text;
        assert_ne!(joke, more);
    }
}
