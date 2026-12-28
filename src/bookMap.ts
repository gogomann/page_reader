import type {SpeechBlock,SourceStructure} from './types';
export function bookMap(blocks:SpeechBlock[],sections:SourceStructure['entries']) {
 const rows:{start:number;end:number;y:number;width:number}[]=[];
 const text=blocks.map(b=>b.text).join('');let byte=0,y=3,blank=false;const encoder=new TextEncoder();
 for(const line of text.split('\n')) {
  const content=line.replace(/\r$/u,'');
  if(!content.trim()) {if(!blank)y+=1.8;blank=true;byte+=encoder.encode(line+'\n').length;continue;}blank=false;
  for(let start=0;start<content.length;) {
   let end=Math.min(content.length,start+64);
   if(end<content.length && /[\uDC00-\uDFFF]/u.test(content[end]!))end--;
   const size=encoder.encode(content.slice(start,end)).length;
   rows.push({start:byte,end:byte+size,y,width:Math.max(2,(end-start)/64*82)});byte+=size;y+=2.4;start=end;
  }
  byte+=encoder.encode(line.slice(content.length)+'\n').length;y+=.4;
 }
 // split() has an implicit last newline; row byte anchors never include it.
 const height=Math.max(12,y+3);
 function yAt(offset:number) {if(!rows.length)return 3;let low=0,high=rows.length;while(low<high){const mid=(low+high)>>>1;if(rows[mid]!.end<offset)low=mid+1;else high=mid;}const row=rows[Math.min(low,rows.length-1)]!;return row.y+Math.max(0,Math.min(1,(offset-row.start)/Math.max(1,row.end-row.start)))*2.4;}
 function byteAt(position:number) {let low=0,high=rows.length;while(low<high){const mid=(low+high)>>>1;if(rows[mid]!.y<position)low=mid+1;else high=mid;}return rows[Math.min(low,rows.length-1)]?.start ?? 0;}
 function blockAt(position:number) {const offset=byteAt(position);return blocks.find(b=>b.endByte>offset) ?? blocks[blocks.length-1];}
 const path=rows.map(row=>`M8 ${row.y.toFixed(1)}h${row.width.toFixed(1)}`).join('');
 const dividers=sections.filter(s=>s.startByte>0).map(s=>yAt(s.startByte));
 return {height,path,dividers,yAt,blockAt,byteAt};
}
