import {speakerMentions} from './speakerDetection';

export type FigureScriptConfidence='certain'|'suggested'|'open';
export interface FigureScriptBlock {id:string;speaker:string;text:string;confidence:FigureScriptConfidence;skip?:boolean}
export interface FigureScriptResult {blocks:FigureScriptBlock[];figures:string[];genders?:Record<string,string>}
export interface FigureScriptLlmTask {id:string;text:string;contextBefore:string;contextAfter:string;currentSpeaker:string;confidence:FigureScriptConfidence;candidates:string[]}
export interface FigureScriptLocation {id:string;from:number;to:number}

const narrator='Erzähler';
const quote=/([„»«“"])([\s\S]*?)([“«»”"])/gu;

function attributedSpeaker(context:string,knownNames:string[]) {
  const mentions=speakerMentions(context,knownNames).filter(item=>!item.explicit);
  const item=mentions.find(item=>item.known) ?? mentions[0];
  return item ? {name:item.name,confidence:(item.known?'certain':'suggested') as FigureScriptConfidence} : null;
}

/** A conservative first pass inspired by Text_to_script: it marks uncertainty instead of guessing. */
export function buildFigureScript(text:string,knownNames:string[]=[]):FigureScriptResult {
  const blocks:FigureScriptBlock[]=[];
  const figures=new Set<string>([narrator,...knownNames]);
  let serial=0;
  const add=(speaker:string,part:string,confidence:FigureScriptConfidence)=>{
    if(!part.trim())return;
    blocks.push({id:`script-${serial++}`,speaker,text:part.trim(),confidence});
    if(speaker!=='?')figures.add(speaker.replace(/\?$/u,''));
  };
  const marker=/(?:^|\n)[ \t]*\[([^\]\n]{1,80})\][ \t]*\n?/gu;
  const marked=[...text.matchAll(marker)];
  if(marked.length) {
    if(marked[0]!.index!>0)add(narrator,text.slice(0,marked[0]!.index),'certain');
    for(let i=0;i<marked.length;i++){
      const item=marked[i]!;const raw=item[1]!.trim();const uncertain=raw.endsWith('?');const name=raw.replace(/\?$/u,'')||'?';
      const start=item.index!+item[0].length,end=marked[i+1]?.index ?? text.length;
      add(name,text.slice(start,end),name==='?'?'open':uncertain?'suggested':'certain');
    }
    return {blocks,figures:[...figures]};
  }
  for(const paragraph of text.split(/\n\s*\n/gu)) {
    if(!paragraph.trim())continue;
    const matches=[...paragraph.matchAll(quote)];
    if(!matches.length){add(narrator,paragraph,'certain');continue;}
    let cursor=0;
    for(const match of matches){
      const start=match.index!;if(start>cursor)add(narrator,paragraph.slice(cursor,start),'certain');
      const nearby=paragraph.slice(Math.max(0,start-180),Math.min(paragraph.length,start+match[0].length+180));
      const found=attributedSpeaker(nearby,knownNames);
      add(found?.name ?? '?',match[0],found?.confidence ?? 'open');
      cursor=start+match[0].length;
    }
    if(cursor<paragraph.length)add(narrator,paragraph.slice(cursor),'certain');
  }
  return {blocks,figures:[...figures]};
}

export function applySpeakerAssignments(blocks:FigureScriptBlock[],assignments:{id:string;speaker:string|null}[]) {
  const byId=new Map(assignments.map(item=>[item.id,item.speaker?.trim()||null]));
  return blocks.map(block=>{
    const speaker=byId.get(block.id);return speaker && speaker!==block.speaker?{...block,speaker,confidence:'suggested' as const}:block;
  });
}

export function locateFigureScriptBlocks(source:string,blocks:FigureScriptBlock[]):FigureScriptLocation[] {
 let cursor=0;
 return blocks.map(block=>{
  const relative=source.slice(cursor).indexOf(block.text);
  if(relative<0)throw new Error('Figuren-Skript passt nicht mehr exakt zum Lesetext. Bitte die Regeln erneut anwenden.');
  const from=cursor+relative,to=from+block.text.length;cursor=to;return {id:block.id,from,to};
 });
}

export function editFigureScriptText(source:string,blocks:FigureScriptBlock[],blockId:string,replacement:string|null) {
 const locations=locateFigureScriptBlocks(source,blocks),index=locations.findIndex(location=>location.id===blockId);
 if(index<0)throw new Error('Skriptblock nicht gefunden.');
 const location=locations[index]!;
 if(replacement!==null) {
  if(!replacement.trim())throw new Error('Leeren Text bitte mit „Block löschen“ entfernen.');
  return source.slice(0,location.from)+replacement+source.slice(location.to);
 }
 let from=location.from;
 const previousEnd=index ? locations[index-1]!.to : 0;
 const prefix=source.slice(previousEnd,from);
 const marker=prefix.match(/(?:^|\r?\n)[ \t]*\[[^\]\r\n]{1,80}\][ \t]*(?:\r?\n)?[ \t]*$/u);
 if(marker?.index!==undefined)from=previousEnd+marker.index+(marker[0].startsWith('\n') || marker[0].startsWith('\r') ? marker[0].match(/^\r?\n/u)![0].length : 0);
 const before=source.slice(0,from),after=source.slice(location.to);
 if(/\r?\n\s*\r?\n$/u.test(before) && /^\s*\r?\n/u.test(after))return before+after.replace(/^\s*\r?\n/u,'');
 return before+after;
}

/** Builds the same kind of contextual task sheet as Text_to_script, including locally "certain" rows so the LLM can correct rule errors. */
export function buildFigureScriptLlmTasks(blocks:FigureScriptBlock[],knownFigures:string[]):FigureScriptLlmTask[] {
 return blocks.map((block,index)=>({block,index})).filter(item=>!item.block.skip).map(({block,index})=>{
  const contextBefore=blocks.slice(Math.max(0,index-2),index).map(item=>`[${item.speaker}] ${item.text}`).join('\n');
  const contextAfter=blocks.slice(index+1,index+3).map(item=>`[${item.speaker}] ${item.text}`).join('\n');
  const candidates=[...new Set(speakerMentions(`${contextBefore}\n${block.text}\n${contextAfter}`,knownFigures).map(item=>item.name))];
  return {id:block.id,text:block.text,contextBefore,contextAfter,currentSpeaker:block.speaker,confidence:block.confidence,candidates};
 });
}
