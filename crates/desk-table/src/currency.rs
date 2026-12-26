// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The currencies in use, by code, sign and name (T087, NS-0366): the
//! list follows the Unicode CLDR, and the names are those of iso-codes,
//! which translates them.

use crate::Locale;

/// A currency that some region pays with today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Currency {
    /// The code of ISO 4217.
    pub code: &'static str,
    /// How an amount is marked away from its region, as `A$`: no two
    /// currencies have the same.
    pub sign: &'static str,
    /// The name in English, as iso-codes has it.
    pub name: &'static str,
}

/// Every currency in use, by code.
#[rustfmt::skip]
pub const CURRENCIES: &[Currency] = &[
    Currency { code: "AED", sign: "AED", name: "UAE Dirham" },
    Currency { code: "AFN", sign: "؋", name: "Afghani" },
    Currency { code: "ALL", sign: "ALL", name: "Lek" },
    Currency { code: "AMD", sign: "֏", name: "Armenian Dram" },
    Currency { code: "AOA", sign: "AOA", name: "Kwanza" },
    Currency { code: "ARS", sign: "ARS", name: "Argentine Peso" },
    Currency { code: "AUD", sign: "A$", name: "Australian Dollar" },
    Currency { code: "AWG", sign: "AWG", name: "Aruban Florin" },
    Currency { code: "AZN", sign: "₼", name: "Azerbaijan Manat" },
    Currency { code: "BAM", sign: "BAM", name: "Convertible Mark" },
    Currency { code: "BBD", sign: "BBD", name: "Barbados Dollar" },
    Currency { code: "BDT", sign: "৳", name: "Taka" },
    Currency { code: "BHD", sign: "BHD", name: "Bahraini Dinar" },
    Currency { code: "BIF", sign: "BIF", name: "Burundi Franc" },
    Currency { code: "BMD", sign: "BMD", name: "Bermudian Dollar" },
    Currency { code: "BND", sign: "BND", name: "Brunei Dollar" },
    Currency { code: "BOB", sign: "BOB", name: "Boliviano" },
    Currency { code: "BRL", sign: "R$", name: "Brazilian Real" },
    Currency { code: "BSD", sign: "BSD", name: "Bahamian Dollar" },
    Currency { code: "BTN", sign: "BTN", name: "Ngultrum" },
    Currency { code: "BWP", sign: "BWP", name: "Pula" },
    Currency { code: "BYN", sign: "BYN", name: "Belarusian Ruble" },
    Currency { code: "BZD", sign: "BZD", name: "Belize Dollar" },
    Currency { code: "CAD", sign: "CA$", name: "Canadian Dollar" },
    Currency { code: "CDF", sign: "CDF", name: "Congolese Franc" },
    Currency { code: "CHF", sign: "CHF", name: "Swiss Franc" },
    Currency { code: "CLP", sign: "CLP", name: "Chilean Peso" },
    Currency { code: "CNY", sign: "CN¥", name: "Yuan Renminbi" },
    Currency { code: "COP", sign: "COP", name: "Colombian Peso" },
    Currency { code: "CRC", sign: "₡", name: "Costa Rican Colon" },
    Currency { code: "CUP", sign: "CUP", name: "Cuban Peso" },
    Currency { code: "CVE", sign: "CVE", name: "Cabo Verde Escudo" },
    Currency { code: "CZK", sign: "Kč", name: "Czech Koruna" },
    Currency { code: "DJF", sign: "DJF", name: "Djibouti Franc" },
    Currency { code: "DKK", sign: "DKK", name: "Danish Krone" },
    Currency { code: "DOP", sign: "DOP", name: "Dominican Peso" },
    Currency { code: "DZD", sign: "DZD", name: "Algerian Dinar" },
    Currency { code: "EGP", sign: "EGP", name: "Egyptian Pound" },
    Currency { code: "ERN", sign: "ERN", name: "Nakfa" },
    Currency { code: "ETB", sign: "ETB", name: "Ethiopian Birr" },
    Currency { code: "EUR", sign: "€", name: "Euro" },
    Currency { code: "FJD", sign: "FJD", name: "Fiji Dollar" },
    Currency { code: "FKP", sign: "FKP", name: "Falkland Islands Pound" },
    Currency { code: "GBP", sign: "£", name: "Pound Sterling" },
    Currency { code: "GEL", sign: "₾", name: "Lari" },
    Currency { code: "GHS", sign: "GH₵", name: "Ghana Cedi" },
    Currency { code: "GIP", sign: "GIP", name: "Gibraltar Pound" },
    Currency { code: "GMD", sign: "GMD", name: "Dalasi" },
    Currency { code: "GNF", sign: "GNF", name: "Guinean Franc" },
    Currency { code: "GTQ", sign: "GTQ", name: "Quetzal" },
    Currency { code: "GYD", sign: "GYD", name: "Guyana Dollar" },
    Currency { code: "HKD", sign: "HK$", name: "Hong Kong Dollar" },
    Currency { code: "HNL", sign: "HNL", name: "Lempira" },
    Currency { code: "HTG", sign: "HTG", name: "Gourde" },
    Currency { code: "HUF", sign: "Ft", name: "Forint" },
    Currency { code: "IDR", sign: "IDR", name: "Rupiah" },
    Currency { code: "ILS", sign: "₪", name: "New Israeli Sheqel" },
    Currency { code: "INR", sign: "₹", name: "Indian Rupee" },
    Currency { code: "IQD", sign: "IQD", name: "Iraqi Dinar" },
    Currency { code: "IRR", sign: "IRR", name: "Iranian Rial" },
    Currency { code: "ISK", sign: "ISK", name: "Iceland Krona" },
    Currency { code: "JMD", sign: "JMD", name: "Jamaican Dollar" },
    Currency { code: "JOD", sign: "JOD", name: "Jordanian Dinar" },
    Currency { code: "JPY", sign: "¥", name: "Yen" },
    Currency { code: "KES", sign: "KES", name: "Kenyan Shilling" },
    Currency { code: "KGS", sign: "KGS", name: "Som" },
    Currency { code: "KHR", sign: "៛", name: "Riel" },
    Currency { code: "KMF", sign: "KMF", name: "Comorian Franc" },
    Currency { code: "KPW", sign: "KPW", name: "North Korean Won" },
    Currency { code: "KRW", sign: "₩", name: "Won" },
    Currency { code: "KWD", sign: "KWD", name: "Kuwaiti Dinar" },
    Currency { code: "KYD", sign: "KYD", name: "Cayman Islands Dollar" },
    Currency { code: "KZT", sign: "₸", name: "Tenge" },
    Currency { code: "LAK", sign: "₭", name: "Lao Kip" },
    Currency { code: "LBP", sign: "LBP", name: "Lebanese Pound" },
    Currency { code: "LKR", sign: "LKR", name: "Sri Lanka Rupee" },
    Currency { code: "LRD", sign: "LRD", name: "Liberian Dollar" },
    Currency { code: "LSL", sign: "LSL", name: "Loti" },
    Currency { code: "LYD", sign: "LYD", name: "Libyan Dinar" },
    Currency { code: "MAD", sign: "MAD", name: "Moroccan Dirham" },
    Currency { code: "MDL", sign: "MDL", name: "Moldovan Leu" },
    Currency { code: "MGA", sign: "MGA", name: "Malagasy Ariary" },
    Currency { code: "MKD", sign: "MKD", name: "Denar" },
    Currency { code: "MMK", sign: "MMK", name: "Kyat" },
    Currency { code: "MNT", sign: "₮", name: "Tugrik" },
    Currency { code: "MOP", sign: "MOP", name: "Pataca" },
    Currency { code: "MRU", sign: "MRU", name: "Ouguiya" },
    Currency { code: "MUR", sign: "MUR", name: "Mauritius Rupee" },
    Currency { code: "MVR", sign: "MVR", name: "Rufiyaa" },
    Currency { code: "MWK", sign: "MWK", name: "Malawi Kwacha" },
    Currency { code: "MXN", sign: "MX$", name: "Mexican Peso" },
    Currency { code: "MYR", sign: "MYR", name: "Malaysian Ringgit" },
    Currency { code: "MZN", sign: "MZN", name: "Mozambique Metical" },
    Currency { code: "NAD", sign: "NAD", name: "Namibia Dollar" },
    Currency { code: "NGN", sign: "₦", name: "Naira" },
    Currency { code: "NIO", sign: "NIO", name: "Cordoba Oro" },
    Currency { code: "NOK", sign: "NOK", name: "Norwegian Krone" },
    Currency { code: "NPR", sign: "NPR", name: "Nepalese Rupee" },
    Currency { code: "NZD", sign: "NZ$", name: "New Zealand Dollar" },
    Currency { code: "OMR", sign: "OMR", name: "Rial Omani" },
    Currency { code: "PAB", sign: "PAB", name: "Balboa" },
    Currency { code: "PEN", sign: "PEN", name: "Sol" },
    Currency { code: "PGK", sign: "PGK", name: "Kina" },
    Currency { code: "PHP", sign: "₱", name: "Philippine Peso" },
    Currency { code: "PKR", sign: "PKR", name: "Pakistan Rupee" },
    Currency { code: "PLN", sign: "zł", name: "Zloty" },
    Currency { code: "PYG", sign: "₲", name: "Guarani" },
    Currency { code: "QAR", sign: "QAR", name: "Qatari Rial" },
    Currency { code: "RON", sign: "RON", name: "Romanian Leu" },
    Currency { code: "RSD", sign: "RSD", name: "Serbian Dinar" },
    Currency { code: "RUB", sign: "₽", name: "Russian Ruble" },
    Currency { code: "RWF", sign: "RWF", name: "Rwanda Franc" },
    Currency { code: "SAR", sign: "SAR", name: "Saudi Riyal" },
    Currency { code: "SBD", sign: "SBD", name: "Solomon Islands Dollar" },
    Currency { code: "SCR", sign: "SCR", name: "Seychelles Rupee" },
    Currency { code: "SDG", sign: "SDG", name: "Sudanese Pound" },
    Currency { code: "SEK", sign: "SEK", name: "Swedish Krona" },
    Currency { code: "SGD", sign: "SGD", name: "Singapore Dollar" },
    Currency { code: "SHP", sign: "SHP", name: "Saint Helena Pound" },
    Currency { code: "SLE", sign: "SLE", name: "Leone" },
    Currency { code: "SOS", sign: "SOS", name: "Somali Shilling" },
    Currency { code: "SRD", sign: "SRD", name: "Surinam Dollar" },
    Currency { code: "SSP", sign: "SSP", name: "South Sudanese Pound" },
    Currency { code: "STN", sign: "STN", name: "Dobra" },
    Currency { code: "SYP", sign: "SYP", name: "Syrian Pound" },
    Currency { code: "SZL", sign: "SZL", name: "Lilangeni" },
    Currency { code: "THB", sign: "฿", name: "Baht" },
    Currency { code: "TJS", sign: "TJS", name: "Somoni" },
    Currency { code: "TMT", sign: "TMT", name: "Turkmenistan New Manat" },
    Currency { code: "TND", sign: "TND", name: "Tunisian Dinar" },
    Currency { code: "TOP", sign: "TOP", name: "Pa’anga" },
    Currency { code: "TRY", sign: "₺", name: "Turkish Lira" },
    Currency { code: "TTD", sign: "TTD", name: "Trinidad and Tobago Dollar" },
    Currency { code: "TWD", sign: "NT$", name: "New Taiwan Dollar" },
    Currency { code: "TZS", sign: "TZS", name: "Tanzanian Shilling" },
    Currency { code: "UAH", sign: "₴", name: "Hryvnia" },
    Currency { code: "UGX", sign: "UGX", name: "Uganda Shilling" },
    Currency { code: "USD", sign: "US$", name: "US Dollar" },
    Currency { code: "UYU", sign: "UYU", name: "Peso Uruguayo" },
    Currency { code: "UZS", sign: "UZS", name: "Uzbekistan Sum" },
    Currency { code: "VES", sign: "VES", name: "Bolívar Soberano" },
    Currency { code: "VND", sign: "₫", name: "Dong" },
    Currency { code: "VUV", sign: "VUV", name: "Vatu" },
    Currency { code: "WST", sign: "WST", name: "Tala" },
    Currency { code: "XAF", sign: "FCFA", name: "CFA Franc BEAC" },
    Currency { code: "XCD", sign: "EC$", name: "East Caribbean Dollar" },
    Currency { code: "XCG", sign: "Cg.", name: "Caribbean Guilder" },
    Currency { code: "XOF", sign: "F CFA", name: "CFA Franc BCEAO" },
    Currency { code: "XPF", sign: "CFPF", name: "CFP Franc" },
    Currency { code: "YER", sign: "YER", name: "Yemeni Rial" },
    Currency { code: "ZAR", sign: "ZAR", name: "Rand" },
    Currency { code: "ZMW", sign: "ZMW", name: "Zambian Kwacha" },
    Currency { code: "ZWG", sign: "ZWG", name: "Zimbabwe Gold" },
];

impl Currency {
    /// How an amount is marked in a region: by the code when its sign is that
    /// of the money there, as the yen in China.
    pub fn sign_in(&self, locale: &Locale) -> &'static str {
        if self.code != locale.money && self.sign == locale.currency {
            self.code
        } else {
            self.sign
        }
    }
}

/// The currency of a code.
pub fn currency(code: &str) -> Option<&'static Currency> {
    CURRENCIES.iter().find(|c| c.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::REGIONS;

    /// NS-0366: the menu of the currencies of a region tells them apart by
    /// their signs.
    #[test]
    fn t087_the_signs_of_the_currencies_differ_in_each_region() {
        for region in REGIONS {
            let locale = Locale::from_tag(&format!("en-{}", region.code));
            let others = CURRENCIES.iter().filter(|c| c.code != locale.money);
            let mut signs: Vec<&str> = others.map(|c| c.sign_in(&locale)).collect();
            signs.push(&locale.currency);
            let count = signs.len();
            signs.sort_unstable();
            signs.dedup();
            assert_eq!(signs.len(), count, "{}", region.code);
        }
    }

    /// T087 (NS-0366).
    #[test]
    fn t087_every_region_pays_with_a_currency_of_the_list() {
        for region in REGIONS {
            assert!(currency(region.money).is_some(), "{}", region.code);
        }
        let mut signs: Vec<&str> = CURRENCIES.iter().map(|c| c.sign).collect();
        signs.sort_unstable();
        signs.dedup();
        assert_eq!(signs.len(), CURRENCIES.len());
        assert_eq!(currency("BRL").map(|c| c.sign), Some("R$"));
    }
}
