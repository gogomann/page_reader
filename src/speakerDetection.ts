export interface SpeakerMention { name:string; from:number; to:number; explicit:boolean; known:boolean }

/** Only clear speaker labels and speech attributions are treated as new figure names. */
export function speakerMentions(text:string,knownNames:string[]):SpeakerMention[] {
 const known=new Set(knownNames.map(name=>name.toLocaleLowerCase('de-DE')));
 const result:SpeakerMention[]=[];
 const add=(name:string,from:number,explicit:boolean)=>{
  const clean=name.trim();from+=name.indexOf(clean);if(!/^[\p{Lu}][\p{L} ’'-]*$/u.test(clean) || result.some(item=>from<item.to && from+clean.length>item.from))return;
  result.push({name:clean,from,to:from+clean.length,explicit,known:known.has(clean.toLocaleLowerCase('de-DE'))});
 };
 for(const match of text.matchAll(/(?:^|\n)[ \t]*\[([^\]\n]{1,80})\]/gu)) add(match[1]!,match.index+match[0].indexOf(match[1]!),true);
 for(const match of text.matchAll(/(?:^|\n)[ \t]*([\p{Lu}][\p{L}'’-]*(?:[ -][\p{Lu}][\p{L}'’-]*){0,2})[ \t]*:/gu)) add(match[1]!,match.index+match[0].indexOf(match[1]!),true);
 const name='([\\p{Lu}][\\p{L}’\'-]+)';
 const verb='(?:sagte|fragt|fragte|rief|flüsterte|antwortete|meinte|sprach|ging|kam|sah|lächelte|nickte|dachte|blickte|rannte|says|said|asked|whispered)';
 for(const pattern of [new RegExp(`${name}\\s+${verb}\\b`,'gu'),new RegExp(`\\b${verb}\\s+${name}`,'gu')]) for(const match of text.matchAll(pattern)) add(match[1]!,match.index+match[0].indexOf(match[1]!),false);
 result.sort((a,b)=>a.from-b.from);return result;
}
