// 画面で動かす JavaScript の文字列に、値を埋め込むための書き方。
// JSON.stringify だけでは、< > / と U+2028、U+2029 がそのまま残る。
// これらも \uXXXX に置き換えて、埋め込んだ値がコードとして読まれないようにする。

const UNSAFE = { "<": "\\u003C", ">": "\\u003E", "/": "\\u002F", "\u2028": "\\u2028", "\u2029": "\\u2029" };

/** 値を、JavaScript のコードに埋め込める形の文字列にする。 */
export function js(value) {
  return JSON.stringify(value).replace(/[<>/\u2028\u2029]/g, (c) => UNSAFE[c]);
}
