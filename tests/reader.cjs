'use strict';
// Exercise the shipped path checks using URL objects only. No network or files from a library.
const assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const location=new URL('http://127.0.0.1:1234/');
const context=vm.createContext({location,TextEncoder});
function functions(name,first,last){
 const js=fs.readFileSync(path.join(__dirname,'../frontend',name+'.js'),'utf8');
 const start=js.indexOf('function '+first+'('),end=js.indexOf('function '+last+'(',start);
 assert(start>=0&&end>start);
 vm.runInContext(js.slice(start,end),context)
}
functions('library','validArticlePath','validPosition');
functions('app','articlePath','restrictArticleLinks');
const start=new URL('/book/books/A/First',location);
const resolve=raw=>context.articlePath(new URL(raw,start),'books');
assert.equal(resolve('Next%20page#note'),'A/Next page');
assert.equal(resolve('#note'),'A/First');
assert.equal(resolve('../I/絵.svg'),'I/絵.svg');
assert.equal(resolve('../'),'');
assert.equal(resolve('C%2B%2B%23%3F'),'A/C++#?');
for(const raw of ['../../api/status','/book/books2/A/Other','/book/wiki/A/Other',
    '//127.0.0.1:5678/book/books/A/First','//user@127.0.0.1:1234/book/books/A/First',
    'data:text/plain,hello','/book/books/%2Foutside','%ff','bad%5Cpath','%00',
    '%2e%2e/%2e%2e/api/status','Next%2F..%2Farticle']){
 assert.equal(resolve(raw),null,raw)
}
for(const raw of ['','/A','A/../B','A/./B','A\\B','A\nB','x'.repeat(4096),'日'.repeat(1366),null]){
 assert.equal(context.validArticlePath(raw),false)
}
assert(context.validArticlePath('x'.repeat(4095)));
console.log('Reader links, port and book boundaries, anchors, Unicode and byte limits passed.');
