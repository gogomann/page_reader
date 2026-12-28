// Display-only whitespace reduction. Offsets always refer back to the stored text.
export function compactText(original:string) {
 const edits:{from:number;to:number;start:number;end:number}[]=[];
 let text='',cursor=0;
 const pattern=/^(?:[\t \r]*\n)+|\r?\n(?:[\t \r]*\n){2,}|(?:\r?\n[\t \r]*)+$/gu;
 for(const match of original.matchAll(pattern)) {
  const start=match.index,end=start+match[0].length;
  text+=original.slice(cursor,start);const from=text.length;
  text+=start===0 || end===original.length ? '' : '\n\n';
  edits.push({from,to:text.length,start,end});cursor=end;
 }
 text+=original.slice(cursor);
 function toOriginal(position:number) {
  const p=Math.max(0,Math.min(text.length,position));let delta=0;
  for(const edit of edits) {
   if(p<edit.from) break;
   if(edit.from===edit.to && edit.start>0 && p===edit.from) return edit.start;
   if(p<edit.to) return edit.start+p-edit.from;
   delta+=edit.end-edit.start-(edit.to-edit.from);
  }
  return p+delta;
 }
 function toDisplay(position:number) {
  let delta=0;for(const edit of edits) {if(position<edit.start)break;if(position<edit.end)return edit.from+Math.min(position-edit.start,edit.to-edit.from);delta+=edit.end-edit.start-(edit.to-edit.from);}return Math.max(0,Math.min(text.length,position-delta));
 }
 return {text,toOriginal,toDisplay};
}
