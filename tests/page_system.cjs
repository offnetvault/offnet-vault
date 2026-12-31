'use strict';
// The page scripts expect the helpers at the start of session.js. Tests that
// load only a few scripts take them from here, for Windows or for Linux.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const source=fs.readFileSync(path.join(__dirname,'../frontend/session.js'),'utf8');
const end=source.indexOf('// Only the browser fallback');
assert(end>0);
exports.helpers=source.slice(0,end);
exports.root=system=>({dataset:system==='linux'?{system}:{}});
