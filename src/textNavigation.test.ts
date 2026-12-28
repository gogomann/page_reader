import {expect,it} from 'vitest';
import {paragraphRanges,chapterRanges,byteOffset,characterOffset} from './textNavigation';
it('keeps exact offsets for CRLF, emoji, wrapped lines and blank paragraphs',()=>{
 const text='😀 Anfang\r\nZeile\r\n \r\n\r\nÄ Ende\n\n';
 const result=paragraphRanges(text);
 expect(result.map(p=>text.slice(p.from,p.to))).toEqual(['😀 Anfang\r\nZeile','Ä Ende']);
 expect(characterOffset(text,byteOffset(text,result[1]!.from))).toBe(result[1]!.from);
 expect(paragraphRanges(' \n\n')).toEqual([]);
});
it('navigates thousands of paragraphs without rewriting the text',()=>{
 const text=Array.from({length:3000},(_,i)=>`Absatz ${i} 😀`).join('\n\n');
 const result=paragraphRanges(text);expect(result).toHaveLength(3000);
 expect(text.slice(result[2999]!.from,result[2999]!.to)).toBe('Absatz 2999 😀');
});
it('finds German and English chapter headings as additional navigation anchors',()=>{
 const text='Vorwort\n\nKapitel 1\nAnfang\n\nChapter **\nMiddle\n\nKAPITEL Ende\nSchluss';
 const chapters=chapterRanges(text);
 expect(chapters.map(chapter=>chapter.label)).toEqual(['Kapitel 1','Chapter **','KAPITEL Ende']);
 expect(chapters.map(chapter=>text.slice(chapter.from,chapter.from+chapter.label.length))).toEqual(chapters.map(chapter=>chapter.label));
 expect(chapters[0]!.to).toBe(chapters[1]!.from);
});
