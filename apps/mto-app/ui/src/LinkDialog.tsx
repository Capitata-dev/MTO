// MTO Link を入れる（LinkPc の板の「MTO Link を入れる」）。先に Android のバージョンを選び、
// QR コードはそのアプリの APK（GitHub のリリースの最新版）へ直接つながる。
import { useState } from "react";
import { Button, Dialog } from "./ui";
import { t } from "./text";
import type { PairView } from "./api";

/** 入れるアプリ。standard は Android 11 以降、retro は Android 5.0〜10（MTO Link Retro）。 */
export type LinkApp = "standard" | "retro";

const RELEASE = "https://github.com/Capitata-dev/MTO/releases/latest/download/";

/**
 * それぞれの APK の QR コード（誤り訂正 M、37×37）。segno で作った形をそのまま描く。
 * リリースには、この名前の APK を置く（MTO-Link.apk・MTO-Link-Retro.apk）。
 */
const QR_SIZE = 37;
const APPS: Record<LinkApp, { url: string; qr: string }> = {
  standard: {
    url: `${RELEASE}MTO-Link.apk`,
    qr: "M0 0h7v1h-7zM8 0h4v1h-4zM13 0h1v1h-1zM16 0h2v1h-2zM19 0h4v1h-4zM25 0h2v1h-2zM30 0h7v1h-7zM0 1h1v1h-1zM6 1h1v1h-1zM8 1h2v1h-2zM14 1h1v1h-1zM16 1h1v1h-1zM19 1h1v1h-1zM26 1h1v1h-1zM28 1h1v1h-1zM30 1h1v1h-1zM36 1h1v1h-1zM0 2h1v1h-1zM2 2h3v1h-3zM6 2h1v1h-1zM8 2h1v1h-1zM11 2h3v1h-3zM16 2h1v1h-1zM18 2h2v1h-2zM21 2h1v1h-1zM24 2h3v1h-3zM30 2h1v1h-1zM32 2h3v1h-3zM36 2h1v1h-1zM0 3h1v1h-1zM2 3h3v1h-3zM6 3h1v1h-1zM10 3h2v1h-2zM13 3h4v1h-4zM21 3h1v1h-1zM23 3h3v1h-3zM27 3h2v1h-2zM30 3h1v1h-1zM32 3h3v1h-3zM36 3h1v1h-1zM0 4h1v1h-1zM2 4h3v1h-3zM6 4h1v1h-1zM8 4h1v1h-1zM10 4h1v1h-1zM14 4h3v1h-3zM18 4h1v1h-1zM22 4h1v1h-1zM26 4h1v1h-1zM28 4h1v1h-1zM30 4h1v1h-1zM32 4h3v1h-3zM36 4h1v1h-1zM0 5h1v1h-1zM6 5h1v1h-1zM9 5h4v1h-4zM14 5h2v1h-2zM20 5h2v1h-2zM23 5h2v1h-2zM28 5h1v1h-1zM30 5h1v1h-1zM36 5h1v1h-1zM0 6h7v1h-7zM8 6h1v1h-1zM10 6h1v1h-1zM12 6h1v1h-1zM14 6h1v1h-1zM16 6h1v1h-1zM18 6h1v1h-1zM20 6h1v1h-1zM22 6h1v1h-1zM24 6h1v1h-1zM26 6h1v1h-1zM28 6h1v1h-1zM30 6h7v1h-7zM9 7h1v1h-1zM11 7h1v1h-1zM13 7h3v1h-3zM17 7h3v1h-3zM25 7h1v1h-1zM27 7h2v1h-2zM0 8h1v1h-1zM3 8h7v1h-7zM11 8h2v1h-2zM14 8h2v1h-2zM24 8h1v1h-1zM26 8h1v1h-1zM28 8h2v1h-2zM32 8h1v1h-1zM34 8h3v1h-3zM0 9h1v1h-1zM2 9h1v1h-1zM5 9h1v1h-1zM7 9h1v1h-1zM9 9h3v1h-3zM16 9h3v1h-3zM22 9h2v1h-2zM25 9h3v1h-3zM32 9h2v1h-2zM35 9h1v1h-1zM0 10h1v1h-1zM3 10h1v1h-1zM5 10h2v1h-2zM8 10h2v1h-2zM13 10h1v1h-1zM15 10h2v1h-2zM19 10h7v1h-7zM27 10h1v1h-1zM30 10h1v1h-1zM32 10h1v1h-1zM34 10h1v1h-1zM36 10h1v1h-1zM0 11h3v1h-3zM4 11h2v1h-2zM9 11h6v1h-6zM16 11h2v1h-2zM19 11h2v1h-2zM22 11h2v1h-2zM26 11h1v1h-1zM31 11h1v1h-1zM33 11h4v1h-4zM0 12h1v1h-1zM2 12h2v1h-2zM6 12h1v1h-1zM8 12h2v1h-2zM13 12h3v1h-3zM18 12h1v1h-1zM20 12h1v1h-1zM28 12h1v1h-1zM30 12h2v1h-2zM33 12h1v1h-1zM36 12h1v1h-1zM1 13h1v1h-1zM4 13h2v1h-2zM8 13h1v1h-1zM12 13h5v1h-5zM18 13h2v1h-2zM21 13h1v1h-1zM23 13h1v1h-1zM25 13h3v1h-3zM32 13h2v1h-2zM0 14h1v1h-1zM2 14h1v1h-1zM4 14h3v1h-3zM8 14h2v1h-2zM11 14h5v1h-5zM18 14h3v1h-3zM22 14h1v1h-1zM25 14h5v1h-5zM32 14h3v1h-3zM36 14h1v1h-1zM0 15h1v1h-1zM2 15h2v1h-2zM7 15h2v1h-2zM10 15h1v1h-1zM12 15h1v1h-1zM16 15h1v1h-1zM19 15h1v1h-1zM24 15h1v1h-1zM26 15h4v1h-4zM31 15h1v1h-1zM33 15h3v1h-3zM0 16h1v1h-1zM2 16h1v1h-1zM4 16h1v1h-1zM6 16h3v1h-3zM10 16h2v1h-2zM15 16h1v1h-1zM17 16h4v1h-4zM24 16h4v1h-4zM30 16h2v1h-2zM34 16h3v1h-3zM0 17h1v1h-1zM2 17h2v1h-2zM5 17h1v1h-1zM7 17h4v1h-4zM13 17h1v1h-1zM22 17h2v1h-2zM25 17h1v1h-1zM27 17h1v1h-1zM29 17h1v1h-1zM31 17h1v1h-1zM33 17h1v1h-1zM0 18h1v1h-1zM2 18h1v1h-1zM6 18h1v1h-1zM8 18h2v1h-2zM12 18h2v1h-2zM16 18h1v1h-1zM19 18h5v1h-5zM25 18h1v1h-1zM27 18h3v1h-3zM33 18h2v1h-2zM36 18h1v1h-1zM0 19h1v1h-1zM3 19h2v1h-2zM9 19h3v1h-3zM13 19h4v1h-4zM19 19h2v1h-2zM22 19h1v1h-1zM25 19h1v1h-1zM27 19h7v1h-7zM36 19h1v1h-1zM0 20h4v1h-4zM5 20h2v1h-2zM9 20h1v1h-1zM11 20h1v1h-1zM13 20h2v1h-2zM16 20h2v1h-2zM19 20h1v1h-1zM22 20h3v1h-3zM28 20h6v1h-6zM0 21h2v1h-2zM3 21h2v1h-2zM7 21h2v1h-2zM10 21h1v1h-1zM13 21h1v1h-1zM15 21h1v1h-1zM17 21h1v1h-1zM19 21h5v1h-5zM25 21h3v1h-3zM29 21h1v1h-1zM32 21h1v1h-1zM34 21h2v1h-2zM0 22h1v1h-1zM3 22h1v1h-1zM5 22h2v1h-2zM8 22h2v1h-2zM11 22h3v1h-3zM15 22h2v1h-2zM20 22h1v1h-1zM22 22h4v1h-4zM27 22h2v1h-2zM30 22h2v1h-2zM33 22h1v1h-1zM36 22h1v1h-1zM0 23h1v1h-1zM2 23h1v1h-1zM4 23h2v1h-2zM8 23h2v1h-2zM11 23h4v1h-4zM18 23h3v1h-3zM22 23h3v1h-3zM26 23h1v1h-1zM29 23h6v1h-6zM36 23h1v1h-1zM0 24h3v1h-3zM6 24h1v1h-1zM9 24h1v1h-1zM11 24h1v1h-1zM13 24h1v1h-1zM15 24h1v1h-1zM17 24h1v1h-1zM19 24h2v1h-2zM23 24h3v1h-3zM27 24h2v1h-2zM30 24h1v1h-1zM36 24h1v1h-1zM0 25h2v1h-2zM5 25h1v1h-1zM7 25h1v1h-1zM9 25h6v1h-6zM18 25h4v1h-4zM23 25h2v1h-2zM26 25h3v1h-3zM32 25h1v1h-1zM0 26h2v1h-2zM6 26h1v1h-1zM9 26h2v1h-2zM13 26h1v1h-1zM15 26h1v1h-1zM17 26h5v1h-5zM26 26h2v1h-2zM29 26h2v1h-2zM34 26h3v1h-3zM0 27h1v1h-1zM3 27h2v1h-2zM8 27h2v1h-2zM11 27h4v1h-4zM16 27h1v1h-1zM18 27h3v1h-3zM23 27h1v1h-1zM27 27h1v1h-1zM30 27h7v1h-7zM0 28h1v1h-1zM3 28h4v1h-4zM9 28h1v1h-1zM11 28h2v1h-2zM15 28h1v1h-1zM19 28h1v1h-1zM22 28h1v1h-1zM27 28h6v1h-6zM34 28h2v1h-2zM8 29h6v1h-6zM15 29h1v1h-1zM17 29h4v1h-4zM22 29h1v1h-1zM25 29h1v1h-1zM27 29h2v1h-2zM32 29h1v1h-1zM34 29h2v1h-2zM0 30h7v1h-7zM8 30h1v1h-1zM10 30h2v1h-2zM13 30h1v1h-1zM15 30h5v1h-5zM21 30h3v1h-3zM25 30h1v1h-1zM28 30h1v1h-1zM30 30h1v1h-1zM32 30h1v1h-1zM36 30h1v1h-1zM0 31h1v1h-1zM6 31h1v1h-1zM8 31h3v1h-3zM12 31h2v1h-2zM16 31h1v1h-1zM19 31h1v1h-1zM22 31h1v1h-1zM24 31h2v1h-2zM27 31h2v1h-2zM32 31h1v1h-1zM35 31h1v1h-1zM0 32h1v1h-1zM2 32h3v1h-3zM6 32h1v1h-1zM8 32h1v1h-1zM12 32h3v1h-3zM16 32h1v1h-1zM18 32h2v1h-2zM24 32h9v1h-9zM36 32h1v1h-1zM0 33h1v1h-1zM2 33h3v1h-3zM6 33h1v1h-1zM8 33h3v1h-3zM12 33h1v1h-1zM14 33h1v1h-1zM19 33h1v1h-1zM28 33h3v1h-3zM33 33h2v1h-2zM36 33h1v1h-1zM0 34h1v1h-1zM2 34h3v1h-3zM6 34h1v1h-1zM12 34h1v1h-1zM14 34h1v1h-1zM17 34h1v1h-1zM20 34h10v1h-10zM32 34h2v1h-2zM36 34h1v1h-1zM0 35h1v1h-1zM6 35h1v1h-1zM12 35h1v1h-1zM15 35h1v1h-1zM17 35h1v1h-1zM22 35h2v1h-2zM26 35h2v1h-2zM32 35h5v1h-5zM0 36h7v1h-7zM8 36h2v1h-2zM11 36h2v1h-2zM16 36h1v1h-1zM19 36h2v1h-2zM23 36h2v1h-2zM28 36h1v1h-1zM31 36h1v1h-1zM33 36h1v1h-1zM36 36h1v1h-1z",
  },
  retro: {
    url: `${RELEASE}MTO-Link-Retro.apk`,
    qr: "M0 0h7v1h-7zM10 0h1v1h-1zM13 0h2v1h-2zM18 0h4v1h-4zM23 0h1v1h-1zM28 0h1v1h-1zM30 0h7v1h-7zM0 1h1v1h-1zM6 1h1v1h-1zM10 1h1v1h-1zM12 1h1v1h-1zM14 1h2v1h-2zM21 1h1v1h-1zM25 1h1v1h-1zM27 1h2v1h-2zM30 1h1v1h-1zM36 1h1v1h-1zM0 2h1v1h-1zM2 2h3v1h-3zM6 2h1v1h-1zM8 2h1v1h-1zM12 2h2v1h-2zM18 2h5v1h-5zM24 2h1v1h-1zM26 2h1v1h-1zM28 2h1v1h-1zM30 2h1v1h-1zM32 2h3v1h-3zM36 2h1v1h-1zM0 3h1v1h-1zM2 3h3v1h-3zM6 3h1v1h-1zM8 3h1v1h-1zM10 3h1v1h-1zM13 3h4v1h-4zM19 3h2v1h-2zM22 3h5v1h-5zM30 3h1v1h-1zM32 3h3v1h-3zM36 3h1v1h-1zM0 4h1v1h-1zM2 4h3v1h-3zM6 4h1v1h-1zM8 4h1v1h-1zM10 4h2v1h-2zM14 4h1v1h-1zM18 4h1v1h-1zM20 4h1v1h-1zM22 4h2v1h-2zM28 4h1v1h-1zM30 4h1v1h-1zM32 4h3v1h-3zM36 4h1v1h-1zM0 5h1v1h-1zM6 5h1v1h-1zM8 5h3v1h-3zM12 5h4v1h-4zM18 5h1v1h-1zM20 5h1v1h-1zM22 5h1v1h-1zM24 5h1v1h-1zM27 5h1v1h-1zM30 5h1v1h-1zM36 5h1v1h-1zM0 6h7v1h-7zM8 6h1v1h-1zM10 6h1v1h-1zM12 6h1v1h-1zM14 6h1v1h-1zM16 6h1v1h-1zM18 6h1v1h-1zM20 6h1v1h-1zM22 6h1v1h-1zM24 6h1v1h-1zM26 6h1v1h-1zM28 6h1v1h-1zM30 6h7v1h-7zM8 7h2v1h-2zM12 7h1v1h-1zM14 7h1v1h-1zM20 7h2v1h-2zM26 7h1v1h-1zM28 7h1v1h-1zM0 8h1v1h-1zM2 8h5v1h-5zM9 8h4v1h-4zM16 8h2v1h-2zM19 8h1v1h-1zM22 8h1v1h-1zM24 8h3v1h-3zM30 8h5v1h-5zM1 9h1v1h-1zM3 9h2v1h-2zM10 9h2v1h-2zM14 9h2v1h-2zM17 9h1v1h-1zM19 9h1v1h-1zM21 9h1v1h-1zM23 9h1v1h-1zM25 9h1v1h-1zM28 9h1v1h-1zM34 9h2v1h-2zM0 10h1v1h-1zM4 10h1v1h-1zM6 10h1v1h-1zM9 10h1v1h-1zM11 10h1v1h-1zM13 10h1v1h-1zM15 10h3v1h-3zM20 10h3v1h-3zM24 10h4v1h-4zM29 10h2v1h-2zM34 10h3v1h-3zM0 11h1v1h-1zM3 11h1v1h-1zM7 11h1v1h-1zM9 11h1v1h-1zM11 11h1v1h-1zM15 11h1v1h-1zM19 11h3v1h-3zM26 11h4v1h-4zM31 11h1v1h-1zM36 11h1v1h-1zM0 12h2v1h-2zM3 12h2v1h-2zM6 12h1v1h-1zM11 12h2v1h-2zM15 12h5v1h-5zM22 12h2v1h-2zM25 12h2v1h-2zM29 12h2v1h-2zM32 12h5v1h-5zM1 13h1v1h-1zM4 13h2v1h-2zM12 13h3v1h-3zM16 13h1v1h-1zM18 13h1v1h-1zM20 13h1v1h-1zM23 13h1v1h-1zM31 13h1v1h-1zM0 14h1v1h-1zM3 14h1v1h-1zM5 14h8v1h-8zM15 14h2v1h-2zM18 14h1v1h-1zM20 14h1v1h-1zM26 14h2v1h-2zM29 14h1v1h-1zM31 14h3v1h-3zM36 14h1v1h-1zM0 15h6v1h-6zM7 15h2v1h-2zM10 15h2v1h-2zM13 15h3v1h-3zM18 15h5v1h-5zM24 15h1v1h-1zM29 15h1v1h-1zM31 15h2v1h-2zM35 15h1v1h-1zM0 16h1v1h-1zM2 16h1v1h-1zM6 16h3v1h-3zM10 16h4v1h-4zM15 16h1v1h-1zM17 16h1v1h-1zM19 16h1v1h-1zM23 16h3v1h-3zM27 16h1v1h-1zM29 16h4v1h-4zM34 16h1v1h-1zM36 16h1v1h-1zM1 17h1v1h-1zM3 17h1v1h-1zM8 17h1v1h-1zM10 17h3v1h-3zM15 17h7v1h-7zM25 17h1v1h-1zM28 17h1v1h-1zM31 17h1v1h-1zM34 17h2v1h-2zM0 18h2v1h-2zM3 18h1v1h-1zM5 18h2v1h-2zM9 18h1v1h-1zM11 18h1v1h-1zM14 18h1v1h-1zM17 18h1v1h-1zM21 18h1v1h-1zM26 18h2v1h-2zM31 18h3v1h-3zM35 18h2v1h-2zM0 19h1v1h-1zM7 19h2v1h-2zM12 19h1v1h-1zM14 19h1v1h-1zM16 19h1v1h-1zM19 19h1v1h-1zM21 19h2v1h-2zM26 19h1v1h-1zM28 19h3v1h-3zM36 19h1v1h-1zM1 20h2v1h-2zM4 20h6v1h-6zM11 20h1v1h-1zM17 20h1v1h-1zM23 20h3v1h-3zM29 20h2v1h-2zM32 20h3v1h-3zM0 21h3v1h-3zM9 21h2v1h-2zM13 21h1v1h-1zM16 21h2v1h-2zM19 21h1v1h-1zM23 21h1v1h-1zM25 21h1v1h-1zM28 21h2v1h-2zM33 21h1v1h-1zM35 21h1v1h-1zM1 22h1v1h-1zM3 22h7v1h-7zM11 22h2v1h-2zM14 22h5v1h-5zM21 22h2v1h-2zM24 22h10v1h-10zM35 22h2v1h-2zM2 23h3v1h-3zM9 23h1v1h-1zM14 23h3v1h-3zM19 23h4v1h-4zM24 23h1v1h-1zM26 23h3v1h-3zM30 23h3v1h-3zM35 23h2v1h-2zM0 24h3v1h-3zM5 24h3v1h-3zM9 24h1v1h-1zM11 24h6v1h-6zM18 24h1v1h-1zM20 24h3v1h-3zM24 24h1v1h-1zM26 24h2v1h-2zM29 24h4v1h-4zM34 24h3v1h-3zM0 25h1v1h-1zM2 25h2v1h-2zM5 25h1v1h-1zM8 25h1v1h-1zM12 25h2v1h-2zM15 25h1v1h-1zM18 25h3v1h-3zM22 25h4v1h-4zM28 25h1v1h-1zM31 25h1v1h-1zM33 25h1v1h-1zM0 26h1v1h-1zM2 26h2v1h-2zM5 26h2v1h-2zM9 26h1v1h-1zM11 26h2v1h-2zM15 26h4v1h-4zM21 26h2v1h-2zM25 26h7v1h-7zM35 26h2v1h-2zM0 27h1v1h-1zM2 27h2v1h-2zM5 27h1v1h-1zM8 27h3v1h-3zM15 27h1v1h-1zM18 27h1v1h-1zM20 27h4v1h-4zM26 27h1v1h-1zM28 27h1v1h-1zM30 27h2v1h-2zM35 27h1v1h-1zM0 28h1v1h-1zM2 28h2v1h-2zM6 28h1v1h-1zM10 28h1v1h-1zM13 28h1v1h-1zM15 28h1v1h-1zM17 28h1v1h-1zM20 28h1v1h-1zM22 28h2v1h-2zM26 28h7v1h-7zM34 28h2v1h-2zM8 29h1v1h-1zM11 29h4v1h-4zM16 29h1v1h-1zM18 29h4v1h-4zM23 29h1v1h-1zM25 29h1v1h-1zM28 29h1v1h-1zM32 29h2v1h-2zM0 30h7v1h-7zM11 30h3v1h-3zM15 30h1v1h-1zM18 30h1v1h-1zM20 30h1v1h-1zM26 30h1v1h-1zM28 30h1v1h-1zM30 30h1v1h-1zM32 30h1v1h-1zM34 30h3v1h-3zM0 31h1v1h-1zM6 31h1v1h-1zM8 31h3v1h-3zM13 31h1v1h-1zM15 31h2v1h-2zM18 31h1v1h-1zM20 31h2v1h-2zM24 31h1v1h-1zM26 31h1v1h-1zM28 31h1v1h-1zM32 31h2v1h-2zM35 31h1v1h-1zM0 32h1v1h-1zM2 32h3v1h-3zM6 32h1v1h-1zM8 32h2v1h-2zM11 32h3v1h-3zM18 32h1v1h-1zM20 32h1v1h-1zM22 32h1v1h-1zM24 32h1v1h-1zM26 32h7v1h-7zM34 32h1v1h-1zM36 32h1v1h-1zM0 33h1v1h-1zM2 33h3v1h-3zM6 33h1v1h-1zM8 33h2v1h-2zM12 33h1v1h-1zM14 33h3v1h-3zM18 33h4v1h-4zM26 33h2v1h-2zM29 33h2v1h-2zM32 33h1v1h-1zM36 33h1v1h-1zM0 34h1v1h-1zM2 34h3v1h-3zM6 34h1v1h-1zM8 34h1v1h-1zM14 34h1v1h-1zM20 34h3v1h-3zM24 34h2v1h-2zM27 34h2v1h-2zM33 34h1v1h-1zM35 34h2v1h-2zM0 35h1v1h-1zM6 35h1v1h-1zM10 35h1v1h-1zM12 35h3v1h-3zM16 35h1v1h-1zM20 35h2v1h-2zM26 35h1v1h-1zM28 35h2v1h-2zM32 35h1v1h-1zM36 35h1v1h-1zM0 36h7v1h-7zM8 36h2v1h-2zM12 36h1v1h-1zM14 36h1v1h-1zM17 36h1v1h-1zM22 36h1v1h-1zM24 36h3v1h-3zM29 36h1v1h-1zM32 36h5v1h-5z",
  },
};

/** 初めてつないだ MTO Link とペアにする（LinkPair の板）。6 桁を 3 桁ずつ空けて大きく出す。 */
export function PairDialog({ pair, onCancel }: { pair: PairView; onCancel: () => void }) {
  return (
    <Dialog title={t.pairTitle(pair.name || t.phone)} width={460} onClose={onCancel} foot={<Button large onClick={onCancel}>{t.cancel}</Button>}>
      <div className="pair">
        <span className="n-hero">{`${pair.code.slice(0, 3)} ${pair.code.slice(3)}`}</span>
        <span className="t-sub">{t.pairHint}</span>
      </div>
    </Dialog>
  );
}

/**
 * MTO Link を入れるダイアログ。1 段目で Android のバージョンを選び、2 段目で QR コードと手順を出す。
 * onPick は選んだとき（MTP でつないだスマホは、ここで PC に覚えさせる）。
 */
export function LinkDialog({ onClose, onPick }: { onClose: () => void; onPick?: (app: LinkApp) => void }) {
  const [app, setApp] = useState<LinkApp | null>(null);
  if (!app) {
    return (
      <Dialog title={t.linkTitle} width={580} onClose={onClose} foot={<><span /><Button large onClick={onClose}>{t.close}</Button></>}>
        <span className="t-sub">{t.linkVersion}</span>
        <div className="vp">
          {(["standard", "retro"] as const).map((a) => (
            <button key={a} type="button" onClick={() => { setApp(a); onPick?.(a); }}>
              <span className="v1">{t.linkRange[a]}</span>
              <span className="v2">{t.linkApp[a]}</span>
            </button>
          ))}
        </div>
        <span className="t-sub">{t.linkCheck}</span>
      </Dialog>
    );
  }
  const a = APPS[app];
  return (
    <Dialog
      title={t.linkTitle}
      width={580}
      onClose={onClose}
      foot={<><Button kind="text" onClick={() => setApp(null)}>{t.back}</Button><Button large onClick={onClose}>{t.close}</Button></>}
    >
      <div className="lk">
        <svg viewBox={`-2 -2 ${QR_SIZE + 4} ${QR_SIZE + 4}`} width={168} height={168} role="img" aria-label={a.url}>
          <rect x={-2} y={-2} width={QR_SIZE + 4} height={QR_SIZE + 4} fill="#F2F3F5" />
          <path d={a.qr} fill="#0B0B0D" shapeRendering="crispEdges" />
        </svg>
        <ol>
          {t.linkSteps(t.linkApp[app]).map((s) => (
            <li key={s}>{s}</li>
          ))}
        </ol>
      </div>
      <span className="t-sub">{t.linkNote(t.linkApp[app], t.linkRange[app])}</span>
    </Dialog>
  );
}
