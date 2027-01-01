"use client";
import { useRouter } from "next/navigation";
import { VoucherForm } from "@/components/money";
import { PageHeader } from "@/design-system";
export default function NewVoucher() { const router = useRouter(); return <><PageHeader back={{ href: "/app/accounting/vouchers", label: "Vouchers" }} title="New voucher" sub="It gets its number when it is posted. What you type is kept as a private draft." /><VoucherForm cancel={() => router.push("/app/accounting/vouchers")} done={(id) => router.push(`/app/accounting/vouchers/${id}`)} /></>; }
