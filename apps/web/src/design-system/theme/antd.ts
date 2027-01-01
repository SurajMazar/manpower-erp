import { theme as antd, type ThemeConfig } from "antd";
import { DENSITY, FONT_SIZE, LAYER, MOTION, palette, type Density } from "../tokens";
import { MONO, brand, fontStack, type Tokens } from "./theme";

export type Appearance = { dark: boolean; high: boolean; density: Density; still: boolean };
/** The one place where Ant Design gets its look. Components never set colours or sizes of their own. */
export function antdTheme(t: Tokens, a: Appearance): ThemeConfig {
  const p = palette(a.dark, a.high), b = brand(t, a.dark, a.high), d = DENSITY[a.density], r = t.radius;
  return {
    // The dark algorithm would dull the main colour once more. It is already chosen for a dark surface, with its contrast checked.
    algorithm: a.dark ? [antd.darkAlgorithm, (seed, map) => ({ ...(map ?? antd.darkAlgorithm(seed)), colorPrimary: seed.colorPrimary })] : antd.defaultAlgorithm,
    // One fixed class carries the variables, so that the phone sizes in globals.css can adjust them.
    cssVar: { prefix: "ant", key: "erp" }, hashed: false,
    token: {
      colorPrimary: b.primary, colorInfo: p.info, colorSuccess: p.ok, colorWarning: p.warn, colorError: p.danger, colorLink: b.primaryText, colorLinkHover: b.primaryText, colorLinkActive: b.primaryText,
      colorTextBase: p.text, colorBgBase: p.surface, colorText: p.text, colorTextHeading: p.text, colorTextSecondary: p.muted, colorTextTertiary: p.muted, colorTextDescription: p.muted, colorTextPlaceholder: p.muted, colorTextLabel: p.muted, colorIcon: p.muted, colorIconHover: p.text, colorTextLightSolid: b.onPrimary,
      colorBgContainer: p.surface, colorBgElevated: p.surface, colorBgLayout: p.bg, colorFillAlter: p.surface2, colorBgContainerDisabled: p.surface2, colorTextDisabled: p.muted,
      colorBorder: p.borderStrong, colorBorderSecondary: p.border, colorSplit: p.border, controlItemBgHover: p.surface2, controlItemBgActive: b.primarySoft, controlItemBgActiveHover: b.primarySoft, controlOutlineWidth: 2,
      colorSuccessBg: p.okSoft, colorWarningBg: p.warnSoft, colorErrorBg: p.dangerSoft, colorInfoBg: p.infoSoft, colorSuccessText: p.ok, colorWarningText: p.warn, colorErrorText: p.danger, colorInfoText: p.info,
      fontFamily: fontStack(t.font), fontFamilyCode: MONO, fontSize: t.fontSize, fontSizeHeading1: FONT_SIZE["2xl"], fontSizeHeading2: FONT_SIZE.xl, fontSizeHeading3: FONT_SIZE.lg, fontWeightStrong: 600,
      borderRadius: r, borderRadiusSM: Math.round(r * 0.75), borderRadiusXS: Math.round(r * 0.5), borderRadiusLG: Math.round(r * 1.5), controlHeight: d.control, controlHeightSM: Math.max(26, d.control - 8),
      boxShadow: p.shadow, boxShadowSecondary: p.shadow, motionDurationFast: a.still ? "0s" : MOTION.fast, motionDurationMid: a.still ? "0s" : MOTION.mid, motionDurationSlow: a.still ? "0s" : MOTION.slow, motionEaseOut: MOTION.ease, zIndexPopupBase: LAYER.drawer, wireframe: false,
    },
    components: {
      Button: { primaryShadow: "none", defaultShadow: "none", dangerShadow: "none", fontWeight: 500, paddingInline: 13, dangerColor: a.dark ? "#1a0f0c" : "#ffffff" },
      Table: { headerBg: "transparent", headerColor: p.muted, headerSplitColor: "transparent", headerSortActiveBg: "transparent", headerSortHoverBg: p.surface2, bodySortBg: "transparent", rowHoverBg: p.surface2, rowSelectedBg: b.primarySoft, rowSelectedHoverBg: b.primarySoft, borderColor: p.border, cellPaddingBlock: d.pad, cellPaddingInline: 12, cellPaddingBlockSM: d.pad, cellPaddingBlockMD: d.pad, headerBorderRadius: 0, footerBg: "transparent" },
      Tabs: { horizontalItemGutter: 4, horizontalItemPadding: "9px 12px", itemColor: p.muted, itemSelectedColor: p.text, itemHoverColor: p.text, inkBarColor: p.stamp, titleFontSize: t.fontSize },
      Form: { itemMarginBottom: 0, verticalLabelPadding: "0 0 4px", labelColor: p.text, labelRequiredMarkColor: p.danger },
      Descriptions: { itemPaddingBottom: 10, labelColor: p.muted, labelBg: p.surface2 },
      Menu: { itemHeight: t.nav === "compact" ? 30 : 34, itemMarginInline: 0, itemMarginBlock: 1, itemBorderRadius: r, subMenuItemBorderRadius: r, itemBg: "transparent", subMenuItemBg: "transparent", itemColor: p.text, itemHoverBg: p.surface2, itemSelectedBg: b.primarySoft, itemSelectedColor: b.primaryText, groupTitleColor: p.muted, groupTitleFontSize: 12, activeBarBorderWidth: 0 },
      Layout: { bodyBg: p.bg, headerBg: p.surface, siderBg: b.side, headerHeight: 52, headerPadding: "0 16px" },
      Modal: { titleFontSize: FONT_SIZE.lg + 2, titleLineHeight: 1.4 }, Drawer: { paddingLG: 20 },
      Tooltip: { colorBgSpotlight: p.text, colorTextLightSolid: p.surface }, Tag: { defaultBg: p.surface2, defaultColor: p.muted }, Timeline: { dotBg: p.surface }, Segmented: { trackBg: p.surface2, itemColor: p.muted },
      Alert: { defaultPadding: "9px 12px", withDescriptionPadding: "12px 14px" }, Statistic: { contentFontSize: FONT_SIZE["2xl"], titleFontSize: 13 }, Steps: { titleLineHeight: 24 }, Progress: { defaultColor: b.primary, remainingColor: p.surface2 },
      Empty: { controlHeightLG: 28 }, Collapse: { headerBg: "transparent", contentBg: "transparent" },
    },
  };
}
