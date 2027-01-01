import Markdown from "react-markdown";
/** Written pages. HTML inside the text is not rendered. */
export const Prose = ({ children }: { children: string }) => <div className="prose"><Markdown>{children}</Markdown></div>;
