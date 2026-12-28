export interface Paragraph { from:number; to:number; label:string }
export interface Chapter { from:number; to:number; label:string }
export function paragraphRanges(text:string):Paragraph[] {
  const ranges:Paragraph[]=[];
  let start=0;
  for(const match of text.matchAll(/\r?\n[\t \r]*\n(?:[\t \r]*\n)*/gu)) {
    add(start,match.index); start=match.index+match[0].length;
  }
  add(start,text.length);
  function add(from:number,to:number) {
    if(!text.slice(from,to).trim()) return;
    ranges.push({from,to,label:Array.from(text.slice(from,to).trim().replace(/\s+/gu,' ')).slice(0,65).join('')});
  }
  return ranges;
}
export function chapterRanges(text:string):Chapter[] {
 const found=[...text.matchAll(/^[ \t]*(?:kapitel|chapter)\b[^\r\n]{0,100}$/gimu)].map(match=>({from:match.index!,label:match[0].trim()}));
 return found.map((chapter,index)=>({...chapter,to:found[index+1]?.from ?? text.length}));
}
export function byteOffset(text:string,position:number) { return new TextEncoder().encode(text.slice(0,position)).length; }
export function characterOffset(text:string,byte:number) { return new TextDecoder().decode(new TextEncoder().encode(text).slice(0,byte)).length; }
