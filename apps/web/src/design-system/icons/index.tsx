"use client";
/** The icons of the app by what they mean here. They are decoration next to words, so screen readers skip them. */
import type { AntdIconProps } from "@ant-design/icons/es/components/AntdIcon";
import type { ComponentType } from "react";
import {
  ArrowDownOutlined, ArrowRightOutlined, ArrowUpOutlined, BankOutlined, BarChartOutlined, BarsOutlined,
  BellOutlined, BookOutlined, CalendarOutlined, CarryOutOutlined, CheckCircleOutlined, CheckOutlined,
  CheckSquareOutlined, ClockCircleOutlined, CloseOutlined, ColumnHeightOutlined, ContactsOutlined, ContainerOutlined,
  CopyOutlined, CreditCardOutlined, CustomerServiceOutlined, DatabaseOutlined, DeleteOutlined, DownOutlined,
  DownloadOutlined, EditOutlined, EllipsisOutlined, ExclamationCircleOutlined, ExpandOutlined, EyeInvisibleOutlined,
  EyeOutlined, FieldTimeOutlined, FileDoneOutlined, FileSearchOutlined, FileTextOutlined, FilterOutlined,
  FlagOutlined, GlobalOutlined, HeartOutlined, HolderOutlined, HomeOutlined, IdcardOutlined,
  InboxOutlined, InfoCircleOutlined, InsertRowAboveOutlined, IssuesCloseOutlined, LeftOutlined, LoadingOutlined,
  LockOutlined, LogoutOutlined, MailOutlined, MedicineBoxOutlined, MenuFoldOutlined, MenuOutlined,
  MenuUnfoldOutlined, MessageOutlined, MinusCircleOutlined, MoonOutlined, PaperClipOutlined, PartitionOutlined,
  PhoneOutlined, PlusOutlined, PrinterOutlined, ProfileOutlined, ProjectOutlined, PushpinFilled,
  PushpinOutlined, ReadOutlined, ReloadOutlined, RightOutlined, RotateRightOutlined, SafetyCertificateOutlined,
  SafetyOutlined, SaveOutlined, ScanOutlined, ScheduleOutlined, SearchOutlined, SendOutlined,
  SettingOutlined, ShopOutlined, ShoppingOutlined, SolutionOutlined, SoundOutlined, SunOutlined,
  SwapOutlined, TableOutlined, TeamOutlined, ToolOutlined, UndoOutlined, UnlockOutlined,
  UploadOutlined, UserAddOutlined, UserOutlined, WalletOutlined, WarningOutlined, ZoomInOutlined,
  ZoomOutOutlined,
} from "@ant-design/icons";

export type Icon = ComponentType<AntdIconProps>;
const quiet = (I: ComponentType<AntdIconProps>): Icon => function DecorativeIcon(p) { return <I {...(p["aria-label"] ? {} : { "aria-hidden": true })} {...p} />; };

export const AlertTriangle = quiet(WarningOutlined);
export const Archive = quiet(ContainerOutlined);
export const ArrowDown = quiet(ArrowDownOutlined);
export const ArrowRight = quiet(ArrowRightOutlined);
export const ArrowUp = quiet(ArrowUpOutlined);
export const BarChart3 = quiet(BarChartOutlined);
export const Bars = quiet(MenuOutlined);
export const Bell = quiet(BellOutlined);
export const Board = quiet(InsertRowAboveOutlined);
export const BookOpen = quiet(BookOutlined);
export const BookUser = quiet(ContactsOutlined);
export const Briefcase = quiet(ShoppingOutlined);
export const Building2 = quiet(ShopOutlined);
export const Calendar = quiet(CalendarOutlined);
export const CalendarClock = quiet(ScheduleOutlined);
export const CheckCheck = quiet(IssuesCloseOutlined);
export const CheckCircle2 = quiet(CheckCircleOutlined);
export const CheckSquare = quiet(CheckSquareOutlined);
export const ChevronDown = quiet(DownOutlined);
export const ChevronLeft = quiet(LeftOutlined);
export const ChevronRight = quiet(RightOutlined);
export const ChevronsUpDown = quiet(ColumnHeightOutlined);
export const CircleAlert = quiet(ExclamationCircleOutlined);
export const CircleDashed = quiet(MinusCircleOutlined);
export const ClipboardCheck = quiet(CarryOutOutlined);
export const ClipboardList = quiet(ProfileOutlined);
export const Clock = quiet(ClockCircleOutlined);
export const Columns = quiet(TableOutlined);
export const Copy = quiet(CopyOutlined);
export const Density = quiet(ColumnHeightOutlined);
export const Download = quiet(DownloadOutlined);
export const Drag = quiet(HolderOutlined);
export const Expand = quiet(ExpandOutlined);
export const Eye = quiet(EyeOutlined);
export const EyeOff = quiet(EyeInvisibleOutlined);
export const FileCheck2 = quiet(FileDoneOutlined);
export const FileSignature = quiet(SolutionOutlined);
export const FileText = quiet(FileTextOutlined);
export const FileUp = quiet(UploadOutlined);
export const Filter = quiet(FilterOutlined);
export const Flag = quiet(FlagOutlined);
export const FolderKanban = quiet(ProjectOutlined);
export const Globe = quiet(GlobalOutlined);
export const GraduationCap = quiet(ReadOutlined);
export const HeartHandshake = quiet(HeartOutlined);
export const Home = quiet(HomeOutlined);
export const IdCard = quiet(IdcardOutlined);
export const Info = quiet(InfoCircleOutlined);
export const Landmark = quiet(BankOutlined);
export const LifeBuoy = quiet(CustomerServiceOutlined);
export const List = quiet(BarsOutlined);
export const Loader2 = quiet(LoadingOutlined);
export const Lock = quiet(LockOutlined);
export const LogOut = quiet(LogoutOutlined);
export const Mail = quiet(MailOutlined);
export const MessageSquare = quiet(MessageOutlined);
export const MonitorCog = quiet(FieldTimeOutlined);
export const Moon = quiet(MoonOutlined);
export const MoreHorizontal = quiet(EllipsisOutlined);
export const Panel = quiet(MenuFoldOutlined);
export const PanelOpen = quiet(MenuUnfoldOutlined);
export const Paperclip = quiet(PaperClipOutlined);
export const Passport = quiet(IdcardOutlined);
export const Pencil = quiet(EditOutlined);
export const Phone = quiet(PhoneOutlined);
export const Pin = quiet(PushpinOutlined);
export const PinOn = quiet(PushpinFilled);
export const Plane = quiet(SendOutlined);
export const Plus = quiet(PlusOutlined);
export const Printer = quiet(PrinterOutlined);
export const Receipt = quiet(SwapOutlined);
export const RefreshCw = quiet(ReloadOutlined);
export const Rotate = quiet(RotateRightOutlined);
export const Save = quiet(SaveOutlined);
export const ScanLine = quiet(ScanOutlined);
export const ScrollText = quiet(FileSearchOutlined);
export const Search = quiet(SearchOutlined);
export const Settings = quiet(SettingOutlined);
export const ShieldAlert = quiet(SafetyOutlined);
export const ShieldCheck = quiet(SafetyCertificateOutlined);
export const Stamp = quiet(CreditCardOutlined);
export const Stethoscope = quiet(MedicineBoxOutlined);
export const Sun = quiet(SunOutlined);
export const Tick = quiet(CheckOutlined);
export const Trash2 = quiet(DeleteOutlined);
export const Undo = quiet(UndoOutlined);
export const Unlock = quiet(UnlockOutlined);
export const Upload = quiet(InboxOutlined);
export const UserPlus = quiet(UserAddOutlined);
export const UserRound = quiet(UserOutlined);
export const Users = quiet(TeamOutlined);
export const Volume2 = quiet(SoundOutlined);
export const Wallet = quiet(WalletOutlined);
export const Warehouse = quiet(DatabaseOutlined);
export const Workflow = quiet(PartitionOutlined);
export const Wrench = quiet(ToolOutlined);
export const X = quiet(CloseOutlined);
export const ZoomIn = quiet(ZoomInOutlined);
export const ZoomOut = quiet(ZoomOutOutlined);
