import { LEGS, type Leg } from "../tokens";
/** The five parts of every journey abroad, with their names and colours. Usable on the server and in the browser. */
export const LEG_NAME: Record<Leg, string> = { register: "Registration", select: "Selection", medical: "Medical and training", visa: "Visa and contract", travel: "Departure" };
export const LEG_NE: Record<Leg, string> = { register: "दर्ता", select: "छनोट", medical: "स्वास्थ्य परीक्षण र तालिम", visa: "भिसा र करार", travel: "प्रस्थान" };
export const LEG_BG: Record<Leg, string> = { register: "bg-leg-register", select: "bg-leg-select", medical: "bg-leg-medical", visa: "bg-leg-visa", travel: "bg-leg-travel" };
export const LEG_TEXT: Record<Leg, string> = { register: "text-leg-register", select: "text-leg-select", medical: "text-leg-medical", visa: "text-leg-visa", travel: "text-leg-travel" };
export const asLeg = (x: unknown): Leg => (LEGS as readonly unknown[]).includes(x) ? (x as Leg) : "register";
