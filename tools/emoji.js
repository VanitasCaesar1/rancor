// Makes crates/core/src/emoji.txt. `node tools/emoji.js <folder> crates/core/src/emoji.txt`; the folder holds test.txt (emoji-test.txt
// from unicode.org/Public/emoji) and en.json and pl.json (annotations.json from unicode-org/cldr-json).
const fs=require('fs');const d=process.argv[2];
const en=JSON.parse(fs.readFileSync(d+'/en.json')).annotations.annotations,pl=JSON.parse(fs.readFileSync(d+'/pl.json')).annotations.annotations;
let g='',sub='';const G={'Smileys & Emotion':0,'People & Body':1,'Animals & Nature':2,'Food & Drink':3,'Activities':4,'Travel & Places':5,'Objects':6,'Symbols':7,'Flags':7};
const out=[];
const ann=(t,e)=>{const a=t[e]||t[e.replace(/\ufe0f/g,'')];if(!a)return['',''];const name=(a.tts||[''])[0];
 const have=new Set(name.toLowerCase().split(/[\s:,()-]+/));const w=[];for(const k of a.default||[])for(const x of k.toLowerCase().split(/\s+/))if(x.length>1&&!have.has(x)){have.add(x);w.push(x)}
 return[name,w.slice(0,9).join(' ')]};
for(const l of fs.readFileSync(d+'/test.txt','utf8').split('\n')){
 let m;if(m=l.match(/^# group: (.*)/)){g=m[1];continue} if(m=l.match(/^# subgroup: (.*)/)){sub=m[1];continue}
 m=l.match(/^([0-9A-F ]+?)\s*; fully-qualified\s*# (\S+) E\d+\.\d+ (.*)/);if(!m||!(g in G)||/skin tone/.test(m[3])||/country-flag|subdivision-flag/.test(sub))continue;
 const [n,k]=ann(en,m[2]),[pn,pk]=ann(pl,m[2]);
 out.push([G[g],m[2],n||m[3],k,pn||n||m[3],pk].join('\t'))}
const signs=`→ right arrow|strzałka w prawo
← left arrow|strzałka w lewo
↑ up arrow|strzałka w górę
↓ down arrow|strzałka w dół
↔ arrow both ways|strzałka w obie strony
⇒ double arrow implies|podwójna strzałka wynika
↵ return arrow enter|strzałka enter powrót
• bullet dot|punkt kropka lista
· middle dot|kropka środkowa
… ellipsis dots|wielokropek
– en dash|półpauza myślnik
— em dash|pauza myślnik
„ low quote|cudzysłów otwierający dolny
” right quote|cudzysłów zamykający
“ left quote|cudzysłów angielski otwierający
« left guillemet quote|cudzysłów ostrokątny lewy
» right guillemet quote|cudzysłów ostrokątny prawy
’ apostrophe|apostrof
§ section|paragraf
¶ paragraph pilcrow|akapit
© copyright|prawa autorskie
® registered|znak zastrzeżony
™ trademark|znak towarowy
° degree|stopień
№ number numero|numer
€ euro currency|euro waluta
£ pound currency|funt waluta
¥ yen yuan currency|jen juan waluta
¢ cent currency|cent waluta
₿ bitcoin currency|bitcoin waluta
± plus minus|plus minus
× multiplication times|mnożenie razy
÷ division|dzielenie
≈ approximately equal|w przybliżeniu równe
≠ not equal|nierówne różne
≤ less or equal|mniejsze lub równe
≥ greater or equal|większe lub równe
∞ infinity|nieskończoność
√ square root|pierwiastek
∑ sum sigma|suma sigma
∏ product|iloczyn
∫ integral|całka
∂ partial derivative|pochodna cząstkowa
∆ delta difference|delta różnica
π pi|pi
µ micro mu|mikro
Ω omega ohm|omega om
α alpha|alfa
β beta|beta
λ lambda|lambda
‰ per mille|promil
½ one half fraction|jedna druga ułamek
¼ one quarter fraction|jedna czwarta ułamek
¾ three quarters fraction|trzy czwarte ułamek
¹ superscript one|indeks górny jeden
² superscript two squared|indeks górny dwa kwadrat
³ superscript three cubed|indeks górny trzy sześcian
₂ subscript two|indeks dolny dwa
✓ check mark|ptaszek
✗ cross mark ballot|krzyżyk
★ star filled|gwiazdka pełna
☆ star outline|gwiazdka pusta
■ square filled|kwadrat pełny
□ square outline|kwadrat pusty
● circle filled|koło pełne
○ circle outline|koło puste
▲ triangle up|trójkąt w górę
▼ triangle down|trójkąt w dół
◆ diamond|romb
♪ note music|nuta muzyka
† dagger|krzyż sztylet
¿ inverted question mark|odwrócony znak zapytania
¡ inverted exclamation mark|odwrócony wykrzyknik
ß sharp s eszett|eszett
æ ae ligature|ligatura ae
ø o slash|o przekreślone
⌘ command|command
⌥ option|option
⇧ shift|shift
⌫ backspace delete|backspace usuń`;
for(const l of signs.split('\n')){const s=l.split(' ')[0];const[a,b]=l.slice(s.length+1).split('|');out.push([8,s,a,'',b,''].join('\t'))}
fs.writeFileSync(process.argv[3],out.join('\n')+'\n');console.log(out.length,fs.statSync(process.argv[3]).size);
