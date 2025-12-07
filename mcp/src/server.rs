use longport::{
    Decimal, Error, Market, QuoteContext, TradeContext,
    quote::{
        AdjustType, Candlestick, CapitalDistributionResponse, CapitalFlowLine,
        HistoryMarketTemperatureResponse, MarketTemperature, MarketTradingDays, OptionQuote,
        ParticipantInfo, Period, SecurityBrokers, SecurityDepth, SecurityQuote, SecurityStaticInfo,
        StrikePriceInfo, Trade, TradeSessions,
    },
    trade::{
        AccountBalance, FundPositionChannel, GetHistoryOrdersOptions, MarginRatio, Order,
        OrderDetail, OrderSide, OrderType, OutsideRTH, StockPositionChannel, SubmitOrderOptions,
        SubmitOrderResponse, TimeInForceType,
    },
};
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::{
        router::tool::ToolRouter,
        wrapper::Parameters,
    },
    model::*,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use serde_json::json;
use time::{
    Date, OffsetDateTime, format_description::BorrowedFormatItem, macros::format_description,
};

const DATE_FORMAT: &[BorrowedFormatItem] = format_description!("[year]-[month]-[day]");

#[derive(Clone)]
pub(crate) struct Longport {
    quote_context: QuoteContext,
    trade_context: TradeContext,
    tool_router: ToolRouter<Longport>,
    readonly: bool,
}

impl Longport {
    #[inline]
    pub(crate) fn new(quote_context: QuoteContext, trade_context: TradeContext, readonly: bool) -> Self {
        Self {
            quote_context,
            trade_context,
            tool_router: Self::tool_router(),
            readonly,
        }
    }
}

#[tool_router]
impl Longport {
    /// Get current time.
    #[tool(description = "Get current time")]
    async fn now(&self) -> Result<CallToolResult, McpError> {
        let now = OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        Ok(CallToolResult::success(vec![Content::text(now)]))
    }

    /// Get basic information of the securities.
    #[tool(description = "Get basic information of the securities")]
    async fn static_info(
        &self,
        /// A list of security symbols. (e.g. ["700.HK", "AAPL.US", "000001.SH",
        /// "D05.SG"])
        symbols: Vec<String>,
    ) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.static_info(symbols).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Get the latest price of the securities.
    #[tool(description = "Get the latest price of the securities")]
    async fn quote(&self, symbols: Vec<String>) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.quote(symbols).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Get the latest price of option securities.
    #[tool(description = "Get the latest price of option securities")]
    async fn option_quote(
        &self,
        /// A list of option symbols. (e.g. ["AAPL230317P160000.US",
        /// "AAPL230317C160000.US"]) Maximum 500 symbols per request.
        symbols: Vec<String>,
    ) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.option_quote(symbols).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Get the latest depth of the securities.
    #[tool(description = "Get the latest depth of the securities")]
    async fn depth(&self, symbol: String) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.depth(symbol).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Get the latest trades of the securities.
    #[tool(description = "Get the latest trades of the securities")]
    async fn trades(
        &self,
        symbol: String,
        /// max 1000
        count: usize,
    ) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.trades(symbol, count).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Get the latest n candlesticks of the security.
    #[tool(description = "Get the latest n candlesticks of the security")]
    async fn candlesticks(
        &self,
        symbol: String,
        /// 1m, 2m, 3m, 5m, 10m, 15m, 20m, 30m, 45m, 60m, 120m, 180m, 240m, day,
        /// week, month, quarter, year
        period: String,
        /// last n candlesticks (max: 1000)
        count: usize,
        /// whether to adjust the historical data for splits, dividends, etc.
        /// (required)
        forward_adjust: bool,
        ///  trade sessions (required)
        /// - intraday: regular trading hours
        /// - all: all trading hours (intraday, pre, post, overnight)
        trade_sessions: String,
    ) -> Result<CallToolResult, McpError> {
        let period = match period.as_str() {
            "1m" => Period::OneMinute,
            "2m" => Period::TwoMinute,
            "3m" => Period::ThreeMinute,
            "5m" => Period::FiveMinute,
            "10m" => Period::TenMinute,
            "15m" => Period::FifteenMinute,
            "20m" => Period::TwentyMinute,
            "30m" => Period::ThirtyMinute,
            "45m" => Period::FortyFiveMinute,
            "60m" => Period::SixtyMinute,
            "120m" => Period::TwoHour,
            "180m" => Period::ThreeHour,
            "240m" => Period::FourHour,
            "day" => Period::Day,
            "week" => Period::Week,
            "month" => Period::Month,
            "quarter" => Period::Quarter,
            "year" => Period::Year,
            _ => {
                return Err(McpError::invalid_params(
                    "invalid period",
                    Some(json!({"period": period})),
                ));
            }
        };
        let trade_sessions = match trade_sessions.as_str() {
            "intraday" => TradeSessions::Intraday,
            "all" => TradeSessions::All,
            _ => {
                return Err(McpError::invalid_params(
                    "invalid trade_sessions",
                    Some(json!({"trade_sessions": trade_sessions})),
                ));
            }
        };

        let result = self
            .quote_context
            .candlesticks(
                symbol,
                period,
                count,
                if forward_adjust {
                    AdjustType::ForwardAdjust
                } else {
                    AdjustType::NoAdjust
                },
                trade_sessions,
            )
            .await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Get the trading days between the specified dates.
    ///
    /// The results include the `start_date` and `end_date`.
    #[tool(description = "Get the trading days between the specified dates")]
    async fn trading_days(
        &self,
        /// Market code. (e.g. "HK", "US", "CN", "SG")
        market: String,
        /// Start date of the trading days. (Format: "yyyy-mm-dd")
        start_date: String,
        /// End date of the trading days. (Format: "yyyy-mm-dd")
        end_date: String,
    ) -> Result<CallToolResult, McpError> {
        let market = market.parse::<Market>().map_err(|_| {
            McpError::invalid_params("invalid market", Some(json!({"market": market})))
        })?;
        let start_date = Date::parse(&start_date, DATE_FORMAT).map_err(|_| {
            McpError::invalid_params(
                "invalid start_date format",
                Some(json!({"start_date": start_date})),
            )
        })?;
        let end_date = Date::parse(&end_date, DATE_FORMAT).map_err(|_| {
            McpError::invalid_params(
                "invalid end_date format",
                Some(json!({"end_date": end_date})),
            )
        })?;

        let result = self
            .quote_context
            .trading_days(market, start_date, end_date)
            .await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Returns the real-time broker queue data of security.
    #[tool(description = "Returns the real-time broker queue data of security")]
    async fn broker_queue(&self, symbol: String) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.brokers(symbol).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Returns the participants information.
    #[tool(description = "Returns the participants information")]
    async fn broker_info(&self) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.participants().await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Returns the option chain list of the security.
    #[tool(description = "Returns the option chain list of the security")]
    async fn option_chain_list(&self, symbol: String) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.option_chain_expiry_date_list(symbol).await?;
        let text_results = result
            .into_iter()
            .map(|date| {
                Content::text(
                    date.format(format_description!("[year]-[month]-[day]"))
                        .unwrap(),
                )
            })
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(text_results))
    }

    /// Returns the option chain information of the security.
    #[tool(description = "Returns the option chain information of the security")]
    async fn option_chain_info(
        &self,
        symbol: String,
        /// format: "yyyy-mm-dd"
        expiry_date: String,
    ) -> Result<CallToolResult, McpError> {
        let expiry_date = Date::parse(&expiry_date, format_description!("[year]-[month]-[day]"))
            .map_err(|_| {
                McpError::invalid_params(
                    "invalid expiry_date format",
                    Some(json!({"expiry_date": expiry_date})),
                )
            })?;
        let result = self
            .quote_context
            .option_chain_info_by_date(symbol, expiry_date)
            .await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Returns the capital flow of the security.
    #[tool(description = "Returns the capital flow of the security")]
    async fn capital_flow(&self, symbol: String) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.capital_flow(symbol).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Returns the capital distribution of the security.
    #[tool(description = "Returns the capital distribution of the security")]
    async fn capital_distribution(
        &self,
        symbol: String,
    ) -> Result<CallToolResult, McpError> {
        let result = self.quote_context.capital_distribution(symbol).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Returns the market temperature of the specified market.
    #[tool(description = "Returns the market temperature of the specified market")]
    async fn current_market_temperature(
        &self,
        /// Market code. (e.g. "HK", "US", "CN", "SG")
        market: String,
    ) -> Result<CallToolResult, McpError> {
        let market = market.parse::<Market>().map_err(|_| {
            McpError::invalid_params("invalid market", Some(json!({"market": market})))
        })?;
        let result = self.quote_context.market_temperature(market).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Returns the historical market temperature of the specified market.
    ///
    /// includes the `start` and `end` dates.
    #[tool(description = "Returns the historical market temperature of the specified market")]
    async fn history_market_temperature(
        &self,
        /// Market code. (e.g. "HK", "US", "CN", "SG")
        market: String,
        /// format: "yyyy-mm-dd"
        start: String,
        /// format: "yyyy-mm-dd"
        end: String,
    ) -> Result<CallToolResult, McpError> {
        let market = market.parse::<Market>().map_err(|_| {
            McpError::invalid_params("invalid market", Some(json!({"market": market})))
        })?;
        let start = Date::parse(&start, DATE_FORMAT).map_err(|_| {
            McpError::invalid_params("invalid start format", Some(json!({"start": start})))
        })?;
        let end = Date::parse(&end, DATE_FORMAT).map_err(|_| {
            McpError::invalid_params("invalid end format", Some(json!({"end": end})))
        })?;
        let result = self
            .quote_context
            .history_market_temperature(market, start, end)
            .await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Get the account balance.
    #[tool(description = "Get the account balance")]
    async fn account_balance(&self) -> Result<CallToolResult, McpError> {
        let result = self.trade_context.account_balance(None).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Returns the stock positions.
    #[tool(description = "Returns the stock positions")]
    async fn stock_positions(&self) -> Result<CallToolResult, McpError> {
        let result = self.trade_context.stock_positions(None).await?;
        let json_results = result
            .channels
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Returns the fund positions.
    #[tool(description = "Returns the fund positions")]
    async fn fund_positions(&self) -> Result<CallToolResult, McpError> {
        let result = self.trade_context.fund_positions(None).await?;
        let json_results = result
            .channels
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Returns the initial margin ratio, maintain the margin ratio and
    /// strengthen the margin ratio of stocks.
    #[tool(description = "Returns the initial margin ratio, maintain the margin ratio and strengthen the margin ratio of stocks")]
    async fn magin_ratio(&self, symbol: String) -> Result<CallToolResult, McpError> {
        let result = self.trade_context.margin_ratio(symbol).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Submit an order.
    #[tool(description = "Submit an order")]
    async fn submit_order(
        &self,
        symbol: String,
        /// Order type
        /// LO:	Limit Order
        /// ELO: Enhanced Limit Order
        /// MO: Market Order
        /// AO: At-auction Order
        /// ALO: At-auction Limit Order
        /// ODD: Odd Lots Order
        /// LIT: Limit If Touched
        /// MIT: Market If Touched
        /// TSLPAMT: Trailing Limit If Touched (Trailing Amount)
        /// TSLPPCT: Trailing Limit If Touched (Trailing Percent)
        /// SLO: Special Limit Order. Not Support Replace Order.
        order_type: String,
        /// for LO, ELO, ALO, ODD, LIT
        submitted_price: Option<Decimal>,
        submitted_quantity: Decimal,
        /// for LIT, MIT
        trigger_price: Option<Decimal>,
        /// for TSLPAMT, TSLPPCT
        limit_offset: Option<Decimal>,
        /// for TSLPAMT
        trailing_amount: Option<Decimal>,
        /// for TSLPPCT (0-1)
        trailing_percent: Option<Decimal>,
        /// format: "yyyy-mm-dd"
        expire_date: Option<String>,
        /// Side of the order (Buy or Sell)
        side: String,
        /// - RTH_ONLY: regular trading hour only
        /// - ANY_TIME: any time
        /// - OVERNIGHT: overnight
        outside_rth: Option<String>,
        /// - Day: Day Order
        /// - GTC: Good Till Cancel
        /// - GTD: Good Till Date
        time_in_force: String,
    ) -> Result<CallToolResult, McpError> {
        if self.readonly {
            return Err(McpError::invalid_request(
                "Order submission is disabled in readonly mode",
                None,
            ));
        }

        let mut opts = SubmitOrderOptions::new(
            symbol,
            order_type.parse::<OrderType>().map_err(|_| {
                McpError::invalid_params("invalid order_type", Some(json!({"order_type": order_type})))
            })?,
            side.parse::<OrderSide>().map_err(|_| {
                McpError::invalid_params("invalid side", Some(json!({"side": side})))
            })?,
            submitted_quantity,
            time_in_force.parse::<TimeInForceType>().map_err(|_| {
                McpError::invalid_params(
                    "invalid time_in_force",
                    Some(json!({"time_in_force": time_in_force})),
                )
            })?,
        );

        if let Some(submitted_price) = submitted_price {
            opts = opts.submitted_price(submitted_price);
        }
        if let Some(trigger_price) = trigger_price {
            opts = opts.trigger_price(trigger_price);
        }
        if let Some(limit_offset) = limit_offset {
            opts = opts.limit_offset(limit_offset);
        }
        if let Some(trailing_amount) = trailing_amount {
            opts = opts.trailing_amount(trailing_amount);
        }
        if let Some(trailing_percent) = trailing_percent {
            opts = opts.trailing_percent(trailing_percent);
        }

        if let Some(expire_date) = expire_date {
            opts = opts.expire_date(
                Date::parse(&expire_date, format_description!("[year]-[month]-[day]")).map_err(
                    |_| {
                        McpError::invalid_params(
                            "invalid expire_date format",
                            Some(json!({"expire_date": expire_date})),
                        )
                    },
                )?,
            );
        }

        if let Some(outside_rth) = outside_rth {
            opts = opts.outside_rth(outside_rth.parse::<OutsideRTH>().map_err(|_| {
                McpError::invalid_params("invalid outside_rth", Some(json!({"outside_rth": outside_rth})))
            })?);
        }

        let result = self.trade_context.submit_order(opts).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Cancel an order.
    #[tool(description = "Cancel an order")]
    async fn cancel_order(&self, order_id: String) -> Result<CallToolResult, McpError> {
        if self.readonly {
            return Err(McpError::invalid_request(
                "Order cancellation is disabled in readonly mode",
                None,
            ));
        }
        
        self.trade_context.cancel_order(order_id).await?;
        Ok(CallToolResult::success(vec![Content::text("Order cancelled successfully")]))
    }

    /// Get the order detail.
    #[tool(description = "Get the order detail")]
    async fn order_detail(&self, order_id: String) -> Result<CallToolResult, McpError> {
        let result = self.trade_context.order_detail(order_id).await?;
        Ok(CallToolResult::success(vec![Content::json_item(result)]))
    }

    /// Get the current account's orders for the day.
    #[tool(description = "Get the current account's orders for the day")]
    async fn today_orders(&self) -> Result<CallToolResult, McpError> {
        let result = self.trade_context.today_orders(None).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }

    /// Get the historical orders of the current account.
    ///
    /// does not include today's orders
    #[tool(description = "Get the historical orders of the current account")]
    async fn history_orders(
        &self,
        /// if not provided, default to all symbols
        symbol: Option<String>,
        /// format: RFC3339
        start_at: String,
        /// format: RFC3339
        end_at: String,
    ) -> Result<CallToolResult, McpError> {
        let mut opts = GetHistoryOrdersOptions::new()
            .start_at(
                OffsetDateTime::parse(&start_at, &time::format_description::well_known::Rfc3339)
                    .map_err(|_| {
                        McpError::invalid_params(
                            "invalid start_at format",
                            Some(json!({"start_at": start_at})),
                        )
                    })?,
            )
            .end_at(
                OffsetDateTime::parse(&end_at, &time::format_description::well_known::Rfc3339)
                    .map_err(|_| {
                        McpError::invalid_params(
                            "invalid end_at format",
                            Some(json!({"end_at": end_at})),
                        )
                    })?,
            );

        if let Some(symbol) = symbol {
            opts = opts.symbol(symbol);
        }

        let result = self.trade_context.history_orders(opts).await?;
        let json_results = result
            .into_iter()
            .map(|item| Content::json_item(item))
            .collect::<Vec<_>>();
        Ok(CallToolResult::success(json_results))
    }
}

#[tool_handler]
impl ServerHandler for Longport {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: ServerCapabilities::builder()
                .enable_tools()
                .build(),
            server_info: Implementation::from_build_env(),
            instructions: Some(
                "LongPort OpenAPI MCP Server. Provides access to market data and trading functionality. Use readonly mode to disable trading operations.".to_string(),
            ),
        }
    }

    async fn initialize(
        &self,
        _request: InitializeRequestParam,
        _context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        Ok(self.get_info())
    }
}

// 错误转换
impl From<longport::Error> for McpError {
    fn from(err: longport::Error) -> Self {
        McpError::internal_error(
            "LongPort API error",
            Some(json!({
                "error": err.to_string()
            })),
        )
    }
}
