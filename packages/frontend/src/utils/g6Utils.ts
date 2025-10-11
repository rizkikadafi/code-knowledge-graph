interface G6Graph {
  getZoom: () => number;
  getZoomRange: () => [number, number];
  zoomTo: (zoom: number) => void;
  fitView: (padding: number[]) => void;
}

class G6Utils {
  delta = 0.05;

  zoomSensitivity = 2;

  colorShadeHash: Record<string, Record<number, string>> = {};

  zoomIn(graph: G6Graph | null) {
    if (!graph) return;
    const currentZoom = graph.getZoom();
    const ratioOut = 1 / (1 - this.delta * this.zoomSensitivity);
    const maxZoom = graph.getZoomRange()[1];
    if (ratioOut * currentZoom > maxZoom) return;
    graph.zoomTo(currentZoom * ratioOut);
  }

  zoomOut(graph: G6Graph | null) {
    if (!graph) return;
    const currentZoom = graph.getZoom();
    const ratioIn = 1 - this.delta * this.zoomSensitivity;
    const minZoom = graph.getZoomRange()[0];
    if (ratioIn * currentZoom < minZoom) return;
    graph.zoomTo(currentZoom * ratioIn);
  }

  fitToView(graph: G6Graph | null) {
    if (!graph) return undefined;
    return graph.fitView([20, 20]);
  }

  actualSize(graph: G6Graph | null) {
    if (!graph) return;
    graph.zoomTo(1);
  }

  calcStrLen(str: string): number {
    let len = 0;
    for (let i = 0; i < str.length; ++i) {
      if (str.charCodeAt(i) > 0 && str.charCodeAt(i) < 128) {
        len += 1;
      } else {
        len += 2;
      }
    }
    return len;
  }

  calcTextWidth(str: string, fontSize: number): number {
    const fontWidth = fontSize * 1.3;
    return this.calcStrLen(str) * fontWidth;
  }

  fittingString(str: string, maxWidth: number, fontSize: number): string {
    const adjustedMaxWidth = maxWidth * 2;
    const fontWidth = fontSize * 1.5;
    const width = this.calcTextWidth(str, fontSize);
    const ellipsis = '…';
    if (width > adjustedMaxWidth) {
      const actualLen = Math.floor((adjustedMaxWidth - 10) / fontWidth);
      return str.substring(0, actualLen) + ellipsis;
    }
    return str;
  }

  shadeColor(color: string, percent = -20): string {
    if (this.colorShadeHash[color]?.[percent]) {
      return this.colorShadeHash[color][percent];
    }

    let R = parseInt(color.substring(1, 3), 16);
    let G = parseInt(color.substring(3, 5), 16);
    let B = parseInt(color.substring(5, 7), 16);

    R = parseInt(String((R * (100 + percent)) / 100), 10);
    G = parseInt(String((G * (100 + percent)) / 100), 10);
    B = parseInt(String((B * (100 + percent)) / 100), 10);

    R = R < 255 ? R : 255;
    G = G < 255 ? G : 255;
    B = B < 255 ? B : 255;

    R = Math.round(R);
    G = Math.round(G);
    B = Math.round(B);

    const RR = R.toString(16).length === 1 ? `0${R.toString(16)}` : R.toString(16);
    const GG = G.toString(16).length === 1 ? `0${G.toString(16)}` : G.toString(16);
    const BB = B.toString(16).length === 1 ? `0${B.toString(16)}` : B.toString(16);

    if (!this.colorShadeHash[color]) {
      this.colorShadeHash[color] = {};
    }
    this.colorShadeHash[color][percent] = `#${RR}${GG}${BB}`;

    return `#${RR}${GG}${BB}`;
  }

  getReadableTextColor(bgColor: string): string {
    const color = bgColor.charAt(0) === '#' ? bgColor.substring(1) : bgColor;
    const r = parseInt(color.substring(0, 2), 16);
    const g = parseInt(color.substring(2, 4), 16);
    const b = parseInt(color.substring(4, 6), 16);
    const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
    return luminance > 0.6 ? '#000000' : '#ffffff';
  }
}

export const g6Utils = new G6Utils();
