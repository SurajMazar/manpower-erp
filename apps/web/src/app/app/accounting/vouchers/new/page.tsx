"use client";
import { useRouter } from "next/navigation";
import { VoucherForm } from "@/components/money";
import { PageHeader, Panel } from "@/components/ui";
export default function NewVoucher() { const router = useRouter(); return <><PageHeader back={{ href: "/app/accounting/vouchers", label: "Vouchers" }} title="New voucher" sub="It gets its number when it is posted." /><Panel><VoucherForm cancel={() => router.push("/app/accounting/vouchers")} done={(id) => router.push(`/app/accounting/vouchers/${id}`)} /></Panel></>; }
