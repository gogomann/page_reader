// Model quotes may contain context. Underline the changed words within that quote.
export function errorRange(oldText:string,newText:string):{from:number;to:number} {
  const old=Array.from(oldText), next=Array.from(newText);
  let prefix=0; while(prefix<old.length && prefix<next.length && old[prefix]===next[prefix]) prefix++;
  let suffix=0; while(suffix<old.length-prefix && suffix<next.length-prefix && old[old.length-1-suffix]===next[next.length-1-suffix]) suffix++;
  let end=old.length-suffix;
  const word=(c:string|undefined)=>Boolean(c && /[\p{L}\p{N}_'-]/u.test(c));
  while(prefix>0 && word(old[prefix-1])) prefix--;
  while(end<old.length && word(old[end])) end++;
  return {from:old.slice(0,prefix).join('').length,to:old.slice(0,end).join('').length};
}
export function intersects(a:{from:number;to:number},b:{from:number;to:number}) {
  return a.from===a.to ? b.from<=a.from && b.to>=a.to : b.from===b.to ? a.from<=b.from && a.to>=b.to : a.from<b.to && a.to>b.from;
}
